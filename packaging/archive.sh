#!/usr/bin/env bash
# Packs dist/stage/<target>/ (see build.sh) into an archive to unpack and run
# without installing: dist/packages/slotpilot-v<version>-<target>.tar.gz, for
# Windows .zip (needs 7z).
set -euo pipefail
cd "$(dirname "$0")/.."

target=${1:?usage: packaging/archive.sh <target>}
name=slotpilot-v$(packaging/version.sh file)-$target
folder=$PWD/dist/packages
mkdir -p "$folder" dist/archive
rm -rf "dist/archive/${name:?}" "$folder/$name.zip" "$folder/$name.tar.gz"
cp -R "dist/stage/$target" "dist/archive/$name"
cd dist/archive
case "$target" in
  *windows*) 7z a -tzip "$folder/$name.zip" "$name" > /dev/null ;;
  *) tar -czf "$folder/$name.tar.gz" "$name" ;;
esac
