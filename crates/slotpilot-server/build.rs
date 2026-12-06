//! Rebuilds the service when the built UI in `ui/dist` changes, since
//! release builds carry it inside the binary (see `src/ui.rs`), and warns
//! when a release build has no UI to carry.

use std::path::Path;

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
}
