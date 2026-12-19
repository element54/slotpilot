//! The example plugins in `examples/plugins/` are packages without a
//! problem: each folder keeps every rule of the package's check, its
//! manifest keeps the schema, and it uploads as a ZIP file (with its folder
//! at the top, as one zips a folder) into a data folder, where it is listed
//! as a plugin without a problem and with the same checksum. Whether their
//! modules mount and unmount is the UI's test
//! (`ui/src/lib/plugin/examples.test.ts`), whether they keep to the type
//! file `ui/scripts/plugin-types.test.ts`.

use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;
use slotpilot_store::Database;
use slotpilot_store::extensions::{Extensions, FolderSource, check_package};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const EXTENSION_SCHEMA: &str = include_str!("../../../schemas/slotpilot.extension.v1.schema.json");

/// The folders of the example plugins, by name.
fn examples() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(&root)
        .expect("examples/plugins is there")
        .map(|entry| entry.unwrap())
        .filter(|entry| entry.file_type().unwrap().is_dir())
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    found.sort();
    found
}

/// Every file below `folder`, by its path from `prefix` on.
fn files_of(folder: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap())
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            files_of(&entry.path(), &format!("{path}/"), out);
        } else {
            out.push((path, fs::read(entry.path()).unwrap()));
        }
    }
}

/// The folder `name` as a ZIP file holding it at its top.
fn zipped(name: &str, folder: &Path) -> Vec<u8> {
    let mut files = Vec::new();
    files_of(folder, &format!("{name}/"), &mut files);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in files {
        zip.start_file(path, SimpleFileOptions::default()).unwrap();
        zip.write_all(&bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

#[test]
fn there_is_the_example_of_a_view_and_a_block() {
    let names: Vec<String> = examples().into_iter().map(|(name, _)| name).collect();
    assert!(names.contains(&"board-view".to_owned()), "{names:?}");
}

#[test]
fn every_example_plugin_is_a_package_without_a_problem() {
    for (name, folder) in examples() {
        let checked = check_package(&FolderSource::new(&folder), Some(&name), false)
            .unwrap_or_else(|problem| panic!("{name}: {problem:?}"));
        assert!(checked.manifest.has_plugins(), "{name}");
        for plugin in &checked.manifest.plugins {
            assert!(
                !plugin.content.views.is_empty() || !plugin.content.blocks.is_empty(),
                "{name} brings a view or a block"
            );
        }
    }
}

#[test]
fn every_example_plugin_keeps_the_schema() {
    let schema: Value = serde_json::from_str(EXTENSION_SCHEMA).unwrap();
    let validator = jsonschema::draft202012::new(&schema).unwrap();
    for (name, folder) in examples() {
        let manifest: Value =
            serde_json::from_slice(&fs::read(folder.join("extension.json")).unwrap()).unwrap();
        let errors: Vec<String> = validator
            .iter_errors(&manifest)
            .map(|error| format!("{}: {error}", error.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn every_example_plugin_uploads_as_a_zip_file_and_lists_without_a_problem() {
    for (name, folder) in examples() {
        let data = tempfile::tempdir().unwrap();
        let extensions = Extensions::new(data.path());
        let db = Database::open_in_memory().unwrap();
        let package = extensions
            .import(&db, &zipped(&name, &folder), false)
            .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(package.id, name);
        assert_eq!(package.problem, None, "{name}");
        let checked = check_package(&FolderSource::new(&folder), Some(&name), false).unwrap();
        for plugin in &checked.manifest.plugins {
            let listed = extensions
                .plugin(&format!("{name}/{}", plugin.id))
                .unwrap()
                .expect("listed as a plugin");
            assert_eq!(listed.problem, None, "{name}");
            assert_eq!(listed.checksum(), Some(checked.checksum.as_str()), "{name}");
        }
    }
}
