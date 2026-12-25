#!/usr/bin/env bash
# The C compiler for Apple silicon that packaging/macos/lint.sh gives the
# crates with C code: `zig cc`, which brings the headers of macOS along.
#
# The cc crate names the target as Apple's clang wants it (`-arch arm64` or
# `--target=arm64-apple-macosx`), which Zig refuses; it gets its own name for
# it instead. ZIG is the zig program.
set -euo pipefail

args=()
while (($#)); do
  case $1 in
    -arch) shift ;;
    --target=*) ;;
    *) args+=("$1") ;;
  esac
  shift
done
exec "${ZIG:?}" cc -target aarch64-macos "${args[@]}"
