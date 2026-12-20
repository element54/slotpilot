#!/usr/bin/env bash
# Unpacks an archive (.tar.gz) and runs the tray and the service from it
# with scratch folders: packaging/test/archive.sh <archive>
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
tar -xzf "${1:?usage: archive.sh <archive>}" -C "$work"
root=$(echo "$work"/slotpilot-*)
trap 'rm -rf "${work:?}"' EXIT

for file in LICENSE README.md third-party/libheif-js-LICENSE.txt \
  third-party/libheif-LICENSE.txt third-party/lucide-LICENSE.txt \
  third-party/swagger-ui-LICENSE.txt third-party/handbook-mdbook-LICENSE.txt; do
  [ -s "$root/$file" ] || {
    echo "FAILED: no $file" >&2
    exit 1
  }
done
"$root/slotpilot-tray" --version
SLOTPILOT_DATA_DIR=$work/data SLOTPILOT_ADDR=127.0.0.1:18084 \
  "$root/slotpilot-server" --no-browser &
"$here/smoke.sh" http://127.0.0.1:18084
kill "$!"
wait "$!"
echo "all fine"
