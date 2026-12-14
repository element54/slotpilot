#!/usr/bin/env bash
# Downloads a tool of one fixed version and checks it; keeps it in
# dist/tools/ and prints its path.
#
#   packaging/fetch.sh <name> <sha256> <url>
set -euo pipefail
cd "$(dirname "$0")/.."

name=${1:?} sha256=${2:?} url=${3:?}
file=$PWD/dist/tools/$name
check() { echo "$sha256  $1" | sha256sum --check --status; }

mkdir -p dist/tools
if ! [ -f "$file" ] || ! check "$file"; then
  curl -fsSL --retry 3 -o "$file.part" "$url"
  check "$file.part" || {
    echo "$url is not what it should be: $(sha256sum "$file.part")" >&2
    exit 1
  }
  mv "$file.part" "$file"
fi
echo "$file"
