#!/usr/bin/env bash
# Fetches mdBook, of a fixed version, for this machine into dist/tools/ and
# prints the path of the program. Packages and CI build the handbook with it:
#
#   "$(packaging/mdbook.sh)" build docs/user
#
# The release archives from https://github.com/rust-lang/mdBook/releases,
# checked by their SHA-256 (as GitHub lists them for the release, and
# checked against the downloads). The licences of the files mdBook copies
# into the book are checked in for this version
# (crates/slotpilot-server/third-party/mdbook/): raise both together.
#
# Needs jq. Runs in bash on Linux, macOS and Windows (Git Bash).
set -euo pipefail
cd "$(dirname "$0")/.."

version=0.5.4
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    asset=x86_64-unknown-linux-musl.tar.gz
    sha256=5222beabd3e37dc5be0d18ff99b79058469354db5c220153a1b92db5ba12be89
    ;;
  Linux-aarch64 | Linux-arm64)
    asset=aarch64-unknown-linux-musl.tar.gz
    sha256=753e5c5c363ee8a56972344dcf91466f005a51db84a7aeffe427ae3ef83d6d44
    ;;
  Darwin-arm64)
    asset=aarch64-apple-darwin.tar.gz
    sha256=03e8a6d8b13a2971e0b3280affd03b388373c1485e26f73407c3a76b0b1838df
    ;;
  Darwin-x86_64)
    asset=x86_64-apple-darwin.tar.gz
    sha256=a47d7bf0d5d670cff9ee6cce95537cbeb62dc10704d9e7131ffbd13e2b59a5de
    ;;
  MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64)
    asset=x86_64-pc-windows-msvc.zip
    sha256=8a6b2421aa522de06d746871d2b8fff9c8d71773467e310a4516d2566e7f2de4
    ;;
  *)
    echo "no mdBook $version to fetch for $(uname -s) $(uname -m): install it yourself" >&2
    exit 1
    ;;
esac

licensed=$(jq -r '.[] | select(.name == "mdbook") | .version' \
  crates/slotpilot-server/third-party/mdbook/packages.json | tr -d '\r')
if [ "$licensed" != "$version" ]; then
  echo "mdBook $version is pinned, but the licences in" \
    "crates/slotpilot-server/third-party/mdbook/ are of $licensed: renew them" \
    "(see the README there)" >&2
  exit 1
fi

archive=$(packaging/fetch.sh "mdbook-$version-$asset" "$sha256" \
  "https://github.com/rust-lang/mdBook/releases/download/v$version/mdbook-v$version-$asset")
dir=$PWD/dist/tools/mdbook-$version
program=$dir/mdbook
case "$asset" in *windows*) program=$program.exe ;; esac
if ! [ -f "$program" ]; then
  rm -rf "$dir.part"
  mkdir -p "$dir.part"
  case "$asset" in
    *.zip)
      # Windows only, where Git Bash has no unzip but PowerShell is there.
      powershell -NoProfile -NonInteractive -Command \
        "Expand-Archive -LiteralPath '$(cygpath -w "$archive")' -DestinationPath '$(cygpath -w "$dir.part")'"
      ;;
    *) tar -xzf "$archive" -C "$dir.part" ;;
  esac
  rm -rf "$dir"
  mv "$dir.part" "$dir"
fi
echo "$program"
