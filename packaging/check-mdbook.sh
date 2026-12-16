#!/usr/bin/env bash
# Checks that the mdbook on the path is the version whose files' licences
# the packages carry: the entry `mdbook` in
# crates/slotpilot-server/third-party/mdbook/packages.json. Run it before
# building the handbook for a package:
#
#   packaging/check-mdbook.sh && mdbook build docs/user
#
# After raising mdBook, renew those licences (see the README there).
#
# Needs jq. Runs in bash on Linux, macOS and Windows (Git Bash).
set -euo pipefail
cd "$(dirname "$0")/.."

licensed=$(jq -r '.[] | select(.name == "mdbook") | .version' \
  crates/slotpilot-server/third-party/mdbook/packages.json | tr -d '\r')
command -v mdbook > /dev/null || {
  echo "no mdbook on the path: install mdBook $licensed" >&2
  exit 1
}
# It says "mdbook v0.5.4".
found=$(mdbook --version | tr -d '\r' | sed -n 's/^mdbook v//p')
if [ "$found" != "$licensed" ]; then
  echo "mdbook on the path is ${found:-of an unknown version}, but the" \
    "licences in crates/slotpilot-server/third-party/mdbook/ are of" \
    "mdBook $licensed: build the handbook with mdBook $licensed, or renew" \
    "them (see the README there)" >&2
  exit 1
fi
