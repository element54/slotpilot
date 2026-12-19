//! The themes built into the program, besides the standard (which is no
//! package but the base in the UI's stylesheet).
//!
//! Each is a package as one in the data folder would be, kept in the
//! repository under `builtin/extensions/<id>/` and carried inside the
//! program: a release build embeds the files, a debug build reads them
//! from there. They are checked by the same rules as every package
//! ([`check_package`]), except that their ids are reserved: each must
//! start with [`BUILTIN_PREFIX`], which no package in the data folder may
//! take. They are read once, when first needed.
//!
//! A built-in theme can be chosen, copied and exported, but neither
//! changed nor deleted: it is kept up to date by new versions of the
//! program. It is not in the data folder, so neither in a backup.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use rust_embed::RustEmbed;

use crate::extensions::{
    BUILTIN_PREFIX, CheckedPackage, Invalid, MemorySource, Reason, check_package,
};

/// The packages under `builtin/extensions/`, one folder each (a file at
/// the top, such as its README, is none).
#[derive(RustEmbed)]
#[folder = "../../builtin/extensions/"]
struct Embedded;

/// A theme built into the program.
#[derive(Debug, Clone)]
pub struct BuiltinTheme {
    /// Its folder's name, which is its id if it has no problem.
    pub id: String,
    /// Its files.
    pub source: MemorySource,
    /// The package checked, or its problem (a mistake of the program,
    /// which the tests catch).
    pub checked: Result<CheckedPackage, Invalid>,
}

static BUILTIN: LazyLock<Vec<BuiltinTheme>> = LazyLock::new(|| {
    let mut folders: BTreeMap<String, MemorySource> = BTreeMap::new();
    for path in Embedded::iter() {
        // Files at the top belong to no package.
        let Some((folder, rest)) = path.split_once('/') else {
            continue;
        };
        let Some(file) = Embedded::get(&path) else {
            continue;
        };
        folders
            .entry(folder.to_owned())
            .or_default()
            .files
            .insert(rest.to_owned(), file.data.into_owned());
    }
    folders
        .into_iter()
        .map(|(id, source)| {
            let checked = check(&id, &source);
            if let Err(problem) = &checked {
                tracing::error!("the built-in theme {id} has a problem: {problem}");
            }
            BuiltinTheme {
                id,
                source,
                checked,
            }
        })
        .collect()
});

/// Checks the built-in package in the folder `folder`: by every rule, with
/// an id that starts with [`BUILTIN_PREFIX`], holding one theme and nothing
/// else. The theme is known by the package's id.
pub fn check(folder: &str, source: &MemorySource) -> Result<CheckedPackage, Invalid> {
    if !folder.starts_with(BUILTIN_PREFIX) {
        return Err(Invalid::new(
            Reason::BadId,
            format!("the id {folder:?} of a built-in theme does not start with {BUILTIN_PREFIX}"),
        )
        .with_field("id"));
    }
    let checked = check_package(source, Some(folder), true)?;
    let manifest = &checked.manifest;
    if manifest.themes.len() != 1 || manifest.parts().len() != 1 {
        return Err(Invalid::new(
            Reason::BadManifest,
            "a built-in theme's package holds one theme and nothing else",
        ));
    }
    Ok(checked)
}

/// Every built-in theme, sorted by id.
pub fn builtin_themes() -> &'static [BuiltinTheme] {
    &BUILTIN
}

/// The built-in theme `id`, if there is one.
pub fn builtin_theme(id: &str) -> Option<&'static BuiltinTheme> {
    builtin_themes().iter().find(|theme| theme.id == id)
}

/// Whether `id` is a built-in theme's.
pub fn is_builtin(id: &str) -> bool {
    builtin_theme(id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::{Kind, MANIFEST_FILE, is_reserved_id};

    #[test]
    fn every_package_in_the_folder_is_a_theme_without_a_problem() {
        let themes = builtin_themes();
        assert_eq!(
            themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            [
                "slotpilot-masters-of-the-circuit",
                "slotpilot-neon",
                "slotpilot-scanner"
            ]
        );
        for theme in themes {
            let checked = theme.checked.as_ref().unwrap_or_else(|problem| {
                panic!("{}: {problem}", theme.id);
            });
            assert!(theme.id.starts_with(BUILTIN_PREFIX), "{}", theme.id);
            assert!(is_reserved_id(&theme.id));
            assert_eq!(checked.manifest.id, theme.id);
            assert_eq!(checked.manifest.parts().len(), 1);
            assert_eq!(checked.manifest.themes[0].id, Kind::Theme.as_str());
            assert_eq!(checked.manifest.version, "1.0.0");
            assert_eq!(checked.manifest.license.as_deref(), Some("MIT"));
            assert!(theme.source.files.contains_key(MANIFEST_FILE));
            assert!(theme.source.files.contains_key("LICENSE"));
            assert!(is_builtin(&theme.id));
        }
        assert!(!is_builtin("standard"));
        assert!(!is_builtin("slotpilot-x"));
    }

    #[test]
    fn a_file_at_the_top_of_the_folder_belongs_to_no_theme() {
        // The folder's README is carried along but is no package.
        assert!(Embedded::get("README.md").is_some());
        assert_eq!(builtin_themes().len(), 3);
        assert!(builtin_themes().iter().all(|theme| theme.checked.is_ok()));
        assert!(!is_builtin("README.md"));
    }

    #[test]
    fn each_built_in_theme_sets_every_public_colour_in_both_schemes() {
        let colors: Vec<&str> = crate::theme::public_colors().collect();
        for theme in builtin_themes() {
            let file = theme.checked.as_ref().unwrap().manifest.themes[0]
                .content
                .clone();
            for scheme in [&file.light, &file.dark] {
                let set: Vec<&str> = scheme.keys().map(String::as_str).collect();
                let mut wanted = colors.clone();
                wanted.sort_unstable();
                assert_eq!(set, wanted, "{}", theme.id);
            }
            assert!(file.logo.light.is_some() && file.logo.dark.is_some());
            assert!(file.background.images.light.is_some());
            assert!(file.background.images.dark.is_some());
            // Only bundled fonts, no files of their own.
            assert!(file.fonts.values().all(|font| font.files.is_empty()));
        }
    }

    #[test]
    fn a_built_in_package_needs_the_prefix() {
        let theme = builtin_theme("slotpilot-neon").unwrap();
        let mut source = theme.source.clone();
        let manifest = String::from_utf8(source.files[MANIFEST_FILE].clone()).unwrap();
        source.files.insert(
            MANIFEST_FILE.into(),
            manifest
                .replace("\"slotpilot-neon\"", "\"neon\"")
                .into_bytes(),
        );
        let refused = check("neon", &source).unwrap_err();
        assert_eq!(refused.reason, Reason::BadId);
        assert_eq!(refused.field.as_deref(), Some("id"));
        // The folder's name must still be the id.
        assert_eq!(
            check("slotpilot-other", &theme.source).unwrap_err().reason,
            Reason::IdMismatch
        );
    }

    #[test]
    fn a_built_in_package_holds_one_theme_alone() {
        let theme = builtin_theme("slotpilot-neon").unwrap();
        let mut value: serde_json::Value =
            serde_json::from_slice(&theme.source.files[MANIFEST_FILE]).unwrap();
        let mut second = value["themes"][0].clone();
        second["id"] = "second".into();
        value["themes"].as_array_mut().unwrap().push(second);
        let mut source = theme.source.clone();
        source
            .files
            .insert(MANIFEST_FILE.into(), serde_json::to_vec(&value).unwrap());
        assert_eq!(
            check("slotpilot-neon", &source).unwrap_err().reason,
            Reason::BadManifest
        );
    }
}
