//! Rebuilds the service when the built UI in `ui/dist` or the built
//! handbook in `docs/user/book` changes, since release builds carry them
//! inside the binary (see `src/ui.rs` and `src/docs.rs`), and warns when a
//! release build has either missing. Also writes what the about page
//! shows (see `src/about_api.rs`) to `OUT_DIR`: the commit the service is
//! built from, if known, and the licences of every crate it and the tray are linked with,
//! plus Swagger UI's (see `src/openapi.rs`), whose files the service carries
//! without a crate of their own, with the notices of the libraries bundled in
//! it, checked in under `third-party/swagger-ui/` for the version embedded,
//! and those of the files mdBook copies into the handbook, checked in under
//! `third-party/mdbook/`. The texts of crates published without them are
//! checked in under `third-party/crates/`. Swagger UI's and the handbook's licences also go to
//! `OUT_DIR/third-party/` for the release archives. A list that cannot be
//! made is only a warning, unless `SLOTPILOT_REQUIRE_LICENSES=1` is set (as
//! `packaging/build.sh` does), so no package goes out without the licences.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

fn main() {
    let dist = Path::new("../../ui/dist");
    println!("cargo::rerun-if-changed={}", dist.display());
    let release = std::env::var("PROFILE").is_ok_and(|profile| profile == "release");
    if release && !dist.join("index.html").is_file() {
        println!(
            "cargo::warning=no UI in ui/dist: this binary will not contain the browser UI; \
             run `pnpm --dir ui build` first, or set SLOTPILOT_UI_DIR when starting it"
        );
    }
    let book = Path::new("../../docs/user/book");
    println!("cargo::rerun-if-changed={}", book.display());
    if release && !book.join("index.html").is_file() {
        println!(
            "cargo::warning=no handbook in docs/user/book: this binary will not contain the \
             user handbook; run `mdbook build docs/user` first, or set SLOTPILOT_DOCS_DIR when \
             starting it"
        );
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("commit.txt"), commit().unwrap_or_default()).expect("write commit");
    println!("cargo::rerun-if-changed=../../Cargo.lock");
    println!("cargo::rerun-if-env-changed=SLOTPILOT_REQUIRE_LICENSES");
    let required = std::env::var("SLOTPILOT_REQUIRE_LICENSES").is_ok_and(|value| value == "1");
    let licenses = licenses(&out).unwrap_or_else(|error| {
        if required {
            panic!("no third-party licences for the about page: {error}");
        }
        println!("cargo::warning=no third-party licences for the about page: {error}");
        json!({ "packages": [], "texts": [] })
    });
    fs::write(out.join("licenses.json"), licenses.to_string()).expect("write licences");
}

/// The output of `git` with `args` in the repository, if it ran.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The short id of the commit checked out, if this is a git checkout; the
/// script runs again when it changes.
fn commit() -> Option<String> {
    let mut watched = vec!["HEAD".to_owned(), "packed-refs".to_owned()];
    watched.extend(git(&["symbolic-ref", "-q", "HEAD"]));
    for name in watched {
        if let Some(path) = git(&["rev-parse", "--path-format=absolute", "--git-path", &name]) {
            println!("cargo::rerun-if-changed={path}");
        }
    }
    git(&["rev-parse", "--short=10", "HEAD"])
}

/// Whether a file name looks like a licence or notice.
fn is_license_file(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    [
        "LICENSE",
        "LICENCE",
        "COPYING",
        "NOTICE",
        "UNLICENSE",
        "COPYRIGHT",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

/// Licence files of code a crate bundles from elsewhere (C sources, data
/// tables, copied modules) below its top level, where `license_files` does
/// not look, by crate name and path within the crate. A file missing fails
/// the list, so a new version that moves it is noticed.
const BUNDLED_LICENSE_FILES: &[(&str, &[&str])] = &[
    // libdbus, built from these sources for Bluetooth LE on Linux.
    ("libdbus-sys", &["vendor/dbus/COPYING"]),
    ("regex-syntax", &["src/unicode_tables/LICENSE-UNICODE"]),
    (
        "rfd",
        &["src/backend/xdg_desktop_portal/window_identifier/LICENSE"],
    ),
    (
        "ring",
        &[
            "third_party/fiat/LICENSE",
            "src/polyfill/once_cell/LICENSE-APACHE",
            "src/polyfill/once_cell/LICENSE-MIT",
        ],
    ),
    ("tracing-core", &["src/spin/LICENSE"]),
];

/// The licence files of code that the crate `name` in `dir` bundles, from
/// `BUNDLED_LICENSE_FILES`.
fn bundled_license_files(name: &str, dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut files = BTreeMap::new();
    let paths = BUNDLED_LICENSE_FILES
        .iter()
        .filter(|(crate_name, _)| *crate_name == name)
        .flat_map(|(_, paths)| paths.iter());
    for path in paths {
        let text = fs::read_to_string(dir.join(path))
            .map_err(|error| format!("{name}: {path}: {error}"))?;
        files.insert((*path).to_owned(), text.replace("\r\n", "\n"));
    }
    Ok(files)
}

/// Where the licence texts of crates published without them are checked in,
/// with `packages.json` naming the crates and versions they belong to.
const CRATE_LICENSES: &str = "third-party/crates";

/// Licence files by name, by a crate's name and version.
type FilesByCrate = HashMap<(String, String), BTreeMap<String, String>>;

/// The licence files checked in for crates.
fn crate_license_files() -> Result<FilesByCrate, String> {
    let dir = Path::new(CRATE_LICENSES);
    println!("cargo::rerun-if-changed={}", dir.display());
    let read = |path: &Path| {
        fs::read_to_string(dir.join(path))
            .map(|text| text.replace("\r\n", "\n"))
            .map_err(|error| format!("{}/{}: {error}", dir.display(), path.display()))
    };
    let packages: Vec<Value> = serde_json::from_str(&read(Path::new("packages.json"))?)
        .map_err(|error| format!("{}/packages.json: {error}", dir.display()))?;
    let mut by_crate = HashMap::new();
    for package in &packages {
        let folder = package["folder"].as_str().ok_or("an entry has no folder")?;
        let files = package["files"]
            .as_array()
            .ok_or_else(|| format!("{folder} lists no files"))?
            .iter()
            .map(|name| {
                let name = name.as_str().ok_or("a file name that is no string")?;
                Ok((name.to_owned(), read(&Path::new(folder).join(name))?))
            })
            .collect::<Result<BTreeMap<_, _>, String>>()?;
        let crates = package["crates"]
            .as_object()
            .ok_or_else(|| format!("{folder} lists no crates"))?;
        for (name, version) in crates {
            let version = version.as_str().ok_or("a version that is no string")?;
            by_crate.insert((name.clone(), version.to_owned()), files.clone());
        }
    }
    Ok(by_crate)
}

/// The licence files in a crate's folder (also those in a `LICENSES`
/// folder), by their path within it.
fn license_files(dir: &Path, license_file: Option<&str>) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut add = |relative: String, path: &Path| {
        if let Ok(text) = fs::read_to_string(path) {
            files.insert(relative, text.replace("\r\n", "\n"));
        }
    };
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_license_file(&name) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                for inner in fs::read_dir(&path).into_iter().flatten().flatten() {
                    let inner_name = inner.file_name().to_string_lossy().into_owned();
                    add(format!("{name}/{inner_name}"), &inner.path());
                }
            } else {
                add(name, &path);
            }
        }
    }
    if let Some(file) = license_file {
        add(file.to_owned(), &dir.join(file));
    }
    files
}

/// The crates the service and the tray are linked with on the target it is built for
/// (normal dependencies only, without its own crates), each with its
/// licence and licence files. Identical texts are kept once, in `texts`.
fn licenses(out: &Path) -> Result<Value, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let target = std::env::var("TARGET").map_err(|error| error.to_string())?;
    let output = Command::new(cargo)
        .current_dir("../..")
        .args([
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--offline",
            "--filter-platform",
            &target,
        ])
        .output()
        .map_err(|error| format!("cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value =
        serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;

    let packages: HashMap<&str, &Value> = metadata["packages"]
        .as_array()
        .ok_or("no packages")?
        .iter()
        .filter_map(|package| Some((package["id"].as_str()?, package)))
        .collect();
    let nodes: HashMap<&str, &Value> = metadata["resolve"]["nodes"]
        .as_array()
        .ok_or("no resolve")?
        .iter()
        .filter_map(|node| Some((node["id"].as_str()?, node)))
        .collect();
    let members: BTreeSet<&str> = metadata["workspace_members"]
        .as_array()
        .ok_or("no workspace members")?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut linked = BTreeSet::new();
    // The tray comes with the service, and the about page is the one place
    // that lists licences, so its crates are listed too.
    let mut todo = [env!("CARGO_PKG_NAME"), "slotpilot-tray"]
        .into_iter()
        .map(|name| {
            members
                .iter()
                .find(|id| packages[*id]["name"] == name)
                .copied()
                .ok_or_else(|| format!("{name} is not in the metadata"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    while let Some(id) = todo.pop() {
        if !linked.insert(id) {
            continue;
        }
        let deps = nodes.get(id).and_then(|node| node["deps"].as_array());
        for dep in deps.into_iter().flatten() {
            let normal = dep["dep_kinds"]
                .as_array()
                .is_some_and(|kinds| kinds.iter().any(|kind| kind["kind"].is_null()));
            if let (true, Some(pkg)) = (normal, dep["pkg"].as_str()) {
                todo.push(pkg);
            }
        }
    }

    let folder = |id: &str| {
        packages
            .get(id)
            .and_then(|package| package["manifest_path"].as_str())
            .and_then(|path| Path::new(path).parent())
            .map(Path::to_path_buf)
            .ok_or_else(|| format!("{id} has no folder"))
    };

    let mut texts: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut list = Vec::new();
    let mut add = |name: &Value,
                   version: &Value,
                   license: &Value,
                   repository: &Value,
                   files: BTreeMap<String, String>| {
        let files: Vec<Value> = files
            .into_iter()
            .map(|(name, text)| {
                let at = *index.entry(text.clone()).or_insert_with(|| {
                    texts.push(text);
                    texts.len() - 1
                });
                json!({ "name": name, "text": at })
            })
            .collect();
        list.push(json!({
            "name": name,
            "version": version,
            "license": license,
            "repository": repository,
            "files": files,
        }));
    };
    let mut checked_in = crate_license_files()?;
    for id in linked.iter().filter(|id| !members.contains(*id)) {
        let package = packages[id];
        let dir = folder(id)?;
        let name = package["name"].as_str().unwrap_or_default();
        let version = package["version"].as_str().unwrap_or_default();
        let mut files = license_files(&dir, package["license_file"].as_str());
        files.extend(bundled_license_files(name, &dir)?);
        files.extend(
            checked_in
                .remove(&(name.to_owned(), version.to_owned()))
                .unwrap_or_default(),
        );
        add(
            &package["name"],
            &package["version"],
            &package["license"],
            &package["repository"],
            files,
        );
    }

    // Swagger UI comes as a ZIP in a crate that `utoipa-swagger-ui` builds
    // with, so it is no crate linked with the service: its licence is read
    // from the ZIP.
    let swagger_ui = linked
        .iter()
        .filter(|id| packages[*id]["name"] == "utoipa-swagger-ui")
        .filter_map(|id| nodes.get(id)?["deps"].as_array())
        .flatten()
        .filter_map(|dep| dep["pkg"].as_str())
        .find(|pkg| {
            packages
                .get(pkg)
                .is_some_and(|p| p["name"] == "utoipa-swagger-ui-vendored")
        });
    let third_party = out.join("third-party");
    if let Some(vendored) = swagger_ui {
        let (version, mut files) = swagger_ui_license(&folder(vendored)?)?;
        files.extend(swagger_ui_notices(&version));
        fs::create_dir_all(&third_party).map_err(|error| error.to_string())?;
        for (name, text) in &files {
            let file = if name.starts_with("swagger-ui") {
                name.clone()
            } else {
                format!("swagger-ui-{name}.txt")
            };
            fs::write(third_party.join(file), text).map_err(|error| error.to_string())?;
        }
        add(
            &json!("swagger-ui"),
            &json!(version),
            &json!("Apache-2.0"),
            &json!("https://github.com/swagger-api/swagger-ui"),
            files,
        );
    }
    // The handbook (see `src/docs.rs`): mdBook copies files of its own and
    // of other projects into every book, which release builds carry.
    for (package, files) in handbook_packages()? {
        fs::create_dir_all(&third_party).map_err(|error| error.to_string())?;
        for (name, text) in &files {
            fs::write(third_party.join(format!("handbook-{name}")), text)
                .map_err(|error| error.to_string())?;
        }
        add(
            &package["name"],
            &package["version"],
            &package["license"],
            &package["repository"],
            files,
        );
    }
    list.sort_by_key(|package| {
        (
            package["name"].as_str().unwrap_or_default().to_owned(),
            package["version"].as_str().unwrap_or_default().to_owned(),
        )
    });
    Ok(json!({ "packages": list, "texts": texts }))
}

/// Where the licences of the files mdBook copies into the handbook are
/// checked in, with `packages.json` naming what each belongs to.
const HANDBOOK_LICENSES: &str = "third-party/mdbook";

/// A package's entry (name, version, licence, repository) with its licence
/// files by name.
type ListedPackage = (Value, BTreeMap<String, String>);

/// The projects whose files are in the handbook, as `packages.json` lists
/// them, each with its licence files. A file listed but missing fails the
/// list.
fn handbook_packages() -> Result<Vec<ListedPackage>, String> {
    let dir = Path::new(HANDBOOK_LICENSES);
    println!("cargo::rerun-if-changed={}", dir.display());
    let read = |name: &str| {
        fs::read_to_string(dir.join(name))
            .map(|text| text.replace("\r\n", "\n"))
            .map_err(|error| format!("{}/{name}: {error}", dir.display()))
    };
    let packages: Vec<Value> = serde_json::from_str(&read("packages.json")?)
        .map_err(|error| format!("{}/packages.json: {error}", dir.display()))?;
    packages
        .into_iter()
        .map(|package| {
            let files = package["files"]
                .as_array()
                .ok_or_else(|| format!("{} lists no files", package["name"]))?
                .iter()
                .map(|name| {
                    let name = name.as_str().ok_or("a file name that is no string")?;
                    Ok((name.to_owned(), read(name)?))
                })
                .collect::<Result<BTreeMap<_, _>, String>>()?;
            Ok((package, files))
        })
        .collect()
}

/// Where the notices of the libraries bundled in Swagger UI are checked in,
/// with the Swagger UI version they belong to, beside the crate that carries
/// its ZIP.
const SWAGGER_UI_NOTICES: &str = "third-party/swagger-ui";

/// The notices checked in for the libraries bundled in Swagger UI, by file
/// name. Stops the build if they belong to another version than `version`,
/// the one embedded, so an update cannot leave them stale.
fn swagger_ui_notices(version: &str) -> BTreeMap<String, String> {
    let dir = Path::new(SWAGGER_UI_NOTICES);
    println!("cargo::rerun-if-changed={}", dir.display());
    let read = |name: &str| {
        fs::read_to_string(dir.join(name))
            .unwrap_or_else(|error| panic!("{}/{name}: {error}", dir.display()))
            .replace("\r\n", "\n")
    };
    let noticed = read("VERSION");
    if noticed.trim() != version {
        panic!(
            "the service embeds Swagger UI {version}, but the notices in {} are of {}: \
             take them anew as the README there says and write {version} to VERSION",
            dir.display(),
            noticed.trim()
        );
    }
    [
        "swagger-ui-bundle.js.LICENSE.txt",
        "swagger-ui-standalone-preset.js.LICENSE.txt",
        "swagger-ui-js-yaml.LICENSE.txt",
    ]
    .into_iter()
    .map(|name| (name.to_owned(), read(name)))
    .collect()
}

/// Swagger UI's version and its licence and notice, from the ZIP of its
/// sources in the folder of the crate that carries it (`swagger-ui-<version>/`
/// at the top, `LICENSE` and `NOTICE` in there).
fn swagger_ui_license(dir: &Path) -> Result<(String, BTreeMap<String, String>), String> {
    let zip = [dir.join("res"), dir.to_path_buf()]
        .iter()
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "zip"))
        .ok_or_else(|| format!("no Swagger UI ZIP in {}", dir.display()))?;
    println!("cargo::rerun-if-changed={}", zip.display());
    let file = fs::File::open(&zip).map_err(|error| error.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
    let top = archive
        .file_names()
        .find_map(|name| Some(name.ok()?.split_once('/')?.0.to_owned()))
        .ok_or("an empty Swagger UI ZIP")?;
    let version = top
        .strip_prefix("swagger-ui-")
        .ok_or_else(|| format!("unexpected folder {top} in the Swagger UI ZIP"))?
        .to_owned();
    let mut files = BTreeMap::new();
    for name in ["LICENSE", "NOTICE"] {
        let mut entry = archive
            .by_name(&format!("{top}/{name}"))
            .map_err(|error| format!("{name} of Swagger UI: {error}"))?;
        let mut text = String::new();
        entry
            .read_to_string(&mut text)
            .map_err(|error| error.to_string())?;
        files.insert(name.to_owned(), text.replace("\r\n", "\n"));
    }
    Ok((version, files))
}
