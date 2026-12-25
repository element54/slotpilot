#!/usr/bin/env bash
# Compiles and lints all crates with their tests for macOS (Apple silicon)
# on Linux x86_64, without linking or running anything; warnings are errors.
# CI runs it (the `macos` job of ci.yml).
#
#   packaging/macos/lint.sh
#
# Needs the Rust target (rustup target add aarch64-apple-darwin). SQLite and
# ring compile C code for the target: that takes a compiler that knows macOS
# and its headers, which is Zig, downloaded to dist/tools/.
set -euo pipefail
cd "$(dirname "$0")/../.."

# The SHA-256 is the one in https://ziglang.org/download/index.json.
ZIG_VERSION=0.17.1
ZIG_SHA256=3581863e3cbcfd0fce0efc682ce7e9e93da96668a977791d356a26d2a7e9b17a

name=zig-x86_64-linux-$ZIG_VERSION
archive=$(packaging/fetch.sh "$name.tar.xz" "$ZIG_SHA256" \
  "https://ziglang.org/download/$ZIG_VERSION/$name.tar.xz")
folder=$PWD/dist/tools/$name
if ! [ -d "$folder" ]; then
  # Unpacked beside it first, so a broken-off run leaves no half of it.
  rm -rf "dist/tools/${name:?}.part"
  mkdir "$folder.part"
  tar -xJf "$archive" -C "$folder.part" --strip-components=1
  mv "$folder.part" "$folder"
fi

export ZIG=$folder/zig
export CC_aarch64_apple_darwin=$PWD/packaging/macos/zig-cc.sh
export AR_aarch64_apple_darwin="$ZIG ar"
cargo clippy --workspace --all-targets --locked \
  --target aarch64-apple-darwin -- -D warnings
