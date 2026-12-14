#!/usr/bin/env bash
# Prints the version of the packages built from this checkout, worded as
# each kind of package needs it:
#
#   packaging/version.sh number     1.2.3 (plain, for Windows and macOS)
#   packaging/version.sh file       1.2.3, 1.3.0-rc.1 or
#                                   1.2.3-dev.202612141830.0123abc (file names)
#   packaging/version.sh debian     1.2.3, 1.3.0~rc.1 or
#                                   1.2.3~dev202612141830.0123abc
#
# Only a checkout of the tag of the workspace version is a release. Anything
# else is a trial build on the way to that version, so its Debian version
# sorts before it (and after older trials): the release replaces it.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
test -n "$version"

dev_date=
if [ "${GITHUB_REF_TYPE:-}" != tag ] &&
  ! git describe --exact-match --tags --match "v$version" > /dev/null 2>&1; then
  # The commit's time, so that the same commit gives the same version.
  dev_date=$(TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M)
  commit=$(git rev-parse --short=7 HEAD)
fi

case "${1:-}" in
  number) echo "${version%%[-+]*}" ;;
  file) echo "$version${dev_date:+-dev.$dev_date.$commit}" ;;
  debian) echo "${version/-/\~}${dev_date:+~dev$dev_date.$commit}" ;;
  *)
    echo "usage: $0 number|file|debian" >&2
    exit 2
    ;;
esac
