#!/usr/bin/env bash
# Prints the version of the packages built from this checkout, worded as
# each kind of package needs it:
#
#   packaging/version.sh number     1.2.3 (plain, for Windows and macOS)
#   packaging/version.sh file       1.2.3, 1.3.0-rc.1 or
#                                   1.2.4-dev.202612141830.0123abc (file names)
#   packaging/version.sh debian     1.2.3, 1.3.0~rc.1 or
#                                   1.2.4~dev202612141830.0123abc
#
# Only a checkout of the tag of the workspace version is a release. Anything
# else is a trial build, worded so that its Debian and Arch versions sort
# after the releases before it and before the release it leads to (and
# after older trials):
#
# - while the workspace version has no tag yet, on the way to it:
#   1.2.4 gives 1.2.4-dev.<time>.<commit>, 1.3.0-rc.1 gives
#   1.3.0-rc.1-dev.<time>.<commit>;
# - once its tag exists and this commit comes after it, on the way to the
#   next patch: 1.2.3 gives
#   1.2.4-dev.<time>.<commit>; a pre-release 1.3.0-rc.1 gives
#   1.3.0-rc.1.dev.<time>.<commit>, after it and before rc.2 and 1.3.0.
#
# number stays the workspace version: it is what the programs report.
# A shallow clone (without the tag or the history back to it) cannot tell
# that the version was released and words it as before the release, with a
# warning.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
test -n "$version"

number=${version%%[-+]*}
file=$version
debian=${version/-/\~}
if [ "${GITHUB_REF_TYPE:-}" != tag ] &&
  ! git describe --exact-match --tags --match "v$version" > /dev/null 2>&1; then
  # The commit's time, so that the same commit gives the same version.
  dev="$(TZ=UTC git log -1 --format=%cd --date=format-local:%Y%m%d%H%M).$(git rev-parse --short=7 HEAD)"
  if git rev-parse -q --verify "refs/tags/v$version" > /dev/null &&
    git merge-base --is-ancestor "v$version" HEAD 2> /dev/null; then
    if [ "${version%%+*}" != "$number" ]; then
      # After a pre-release: a further identifier sorts after it.
      file=$version.dev.$dev
      debian=$debian.dev$dev
    else
      next=${number%.*}.$((${number##*.} + 1))
      file=$next-dev.$dev
      debian=$next~dev$dev
    fi
  else
    if [ "$(git rev-parse --is-shallow-repository)" = true ]; then
      echo "version.sh: shallow clone, cannot tell whether v$version is" \
        "released; fetch the history and the tags for a version after it" >&2
    fi
    file=$version-dev.$dev
    debian=$debian~dev$dev
  fi
fi

case "${1:-}" in
  number) echo "$number" ;;
  file) echo "$file" ;;
  debian) echo "$debian" ;;
  *)
    echo "usage: $0 number|file|debian" >&2
    exit 2
    ;;
esac
