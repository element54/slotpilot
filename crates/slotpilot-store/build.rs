//! Rebuilds the store when a theme built into the program changes: release
//! builds carry the packages under `examples/extensions/` inside the binary
//! (see `src/builtin_themes.rs`), and a file added there would otherwise go
//! unnoticed.

fn main() {
    println!("cargo::rerun-if-changed=../../examples/extensions");
}
