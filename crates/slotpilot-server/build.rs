//! Rebuilds the service when the built UI in `ui/dist` changes, since
//! release builds carry it inside the binary (see `src/ui.rs`), and warns
//! when a release build has no UI to carry. Also writes what the about page
//! shows (see `src/about_api.rs`) to `OUT_DIR`: the commit the service is
//! built from, if known, and the licences of every crate it is linked with.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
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

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("commit.txt"), commit().unwrap_or_default()).expect("write commit");
    println!("cargo::rerun-if-changed=../../Cargo.lock");
    let licenses = licenses().unwrap_or_else(|error| {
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

/// The crates the service is linked with on the target it is built for
/// (normal dependencies only, without its own crates), each with its
/// licence and licence files. Identical texts are kept once, in `texts`.
fn licenses() -> Result<Value, String> {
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
    let root = packages
        .values()
        .find(|package| package["name"] == env!("CARGO_PKG_NAME"))
        .and_then(|package| package["id"].as_str())
        .ok_or("the service is not in the metadata")?;

    let mut linked = BTreeSet::new();
    let mut todo = vec![root];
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

    let mut texts: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut list = Vec::new();
    for id in linked.into_iter().filter(|id| !members.contains(id)) {
        let package = packages[id];
        let dir = package["manifest_path"]
            .as_str()
            .and_then(|path| Path::new(path).parent())
            .ok_or("a crate without a folder")?;
        let files: Vec<Value> = license_files(dir, package["license_file"].as_str())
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
            "name": package["name"],
            "version": package["version"],
            "license": package["license"],
            "repository": package["repository"],
            "files": files,
        }));
    }
    list.sort_by_key(|package| {
        (
            package["name"].as_str().unwrap_or_default().to_owned(),
            package["version"].as_str().unwrap_or_default().to_owned(),
        )
    });
    Ok(json!({ "packages": list, "texts": texts }))
}
