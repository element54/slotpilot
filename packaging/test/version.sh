#!/usr/bin/env bash
# Tries packaging/version.sh in throwaway repositories: builds before a
# release, the release, builds after it, pre-releases and a shallow clone
# without the tags. Then checks that the Debian and Arch versions sort as
# intended, with dpkg and vercmp where they are installed.
#
#   packaging/test/version.sh
set -euo pipefail

script=$(cd "$(dirname "$0")/.." && pwd)/version.sh
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
repo=$work/repo
failed=0

# Same commits on every machine, without the user's settings (signing,
# hooks).
unset GITHUB_REF_TYPE
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.invalid
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.invalid
export GIT_AUTHOR_DATE=2026-12-14T18:30:00Z GIT_COMMITTER_DATE=2026-12-14T18:30:00Z
date=202612141830

ok() { echo "ok      $*"; }
bad() {
  echo "FAILED  $*" >&2
  failed=1
}

# commit [<version>]: a new commit, with the workspace version changed.
commit() {
  if [ -n "${1:-}" ]; then
    printf '[workspace.package]\nversion = "%s"\nedition = "2024"\n' "$1" > "$repo/Cargo.toml"
  fi
  date +%N >> "$repo/changes"
  git -C "$repo" add -A
  git -C "$repo" commit -q -m change
}

# expect <checkout> <kind> <wanted>
expect() {
  local got
  got=$("$1/packaging/version.sh" "$2" 2> /dev/null) || got="(failed)"
  if [ "$got" = "$3" ]; then ok "$2 $got"; else bad "$2: wanted $3, got $got"; fi
}

# expect_all <number> <file> <debian>, in the repository.
expect_all() {
  expect "$repo" number "$1"
  expect "$repo" file "$2"
  expect "$repo" debian "$3"
}

sha() { git -C "${1:-$repo}" rev-parse --short=7 HEAD; }

mkdir -p "$repo/packaging"
cp "$script" "$repo/packaging/version.sh"
git init -q -b main "$repo"

echo "== before the first release"
commit 0.1.0
expect_all 0.1.0 "0.1.0-dev.$date.$(sha)" "0.1.0~dev$date.$(sha)"

echo "== the release"
before=$(git -C "$repo" rev-parse HEAD)
commit
git -C "$repo" tag v0.1.0
expect_all 0.1.0 0.1.0 0.1.0

echo "== the release, built by the release workflow"
commit
GITHUB_REF_TYPE=tag expect "$repo" file 0.1.0

echo "== after the release: on the way to the next patch"
expect_all 0.1.0 "0.1.1-dev.$date.$(sha)" "0.1.1~dev$date.$(sha)"

echo "== a commit from before the release, built after it"
git -C "$repo" checkout -q "$before"
expect "$repo" file "0.1.0-dev.$date.$(sha)"
git -C "$repo" checkout -q main

echo "== after the release, in a shallow clone without the tags: as before it"
git clone -q --depth 1 --no-tags "file://$repo" "$work/shallow"
expect "$work/shallow" file "0.1.0-dev.$date.$(sha)"
"$work/shallow/packaging/version.sh" file > /dev/null 2> "$work/warning"
if grep -q v0.1.0 "$work/warning"; then
  ok "warns that it cannot tell"
else
  bad "no warning in the shallow clone"
fi
echo "== the same with the tag fetched, but not the history back to it"
git -C "$work/shallow" fetch -q --depth 1 origin tag v0.1.0
expect "$work/shallow" file "0.1.0-dev.$date.$(sha)"

echo "== the version raised for the next release"
commit 0.2.0
expect_all 0.2.0 "0.2.0-dev.$date.$(sha)" "0.2.0~dev$date.$(sha)"

echo "== after a release with a two-digit patch"
commit 0.2.9
git -C "$repo" tag v0.2.9
commit
expect_all 0.2.9 "0.2.10-dev.$date.$(sha)" "0.2.10~dev$date.$(sha)"

echo "== before a pre-release"
commit 1.3.0-rc.1
expect_all 1.3.0 "1.3.0-rc.1-dev.$date.$(sha)" "1.3.0~rc.1~dev$date.$(sha)"

echo "== the pre-release"
git -C "$repo" tag -a -m rc v1.3.0-rc.1
expect_all 1.3.0 1.3.0-rc.1 1.3.0~rc.1

echo "== after the pre-release: after it, before the next one and the release"
commit
expect_all 1.3.0 "1.3.0-rc.1.dev.$date.$(sha)" "1.3.0~rc.1.dev$date.$(sha)"

echo "== a version without a commit"
expect "$repo" nonsense "(failed)"

# Debian versions from oldest to newest, as the cases above give them.
order=(
  0.1.0~dev202612141830.0123abc
  0.1.0
  0.1.1~dev202612141830.0123abc
  0.1.1~dev202612151200.4567def
  0.1.1
  0.2.0~dev202612141830.0123abc
  0.2.0
  0.2.9
  0.2.10~dev202612141830.0123abc
  1.3.0~rc.1~dev202612141830.0123abc
  1.3.0~rc.1
  1.3.0~rc.1.dev202612141830.0123abc
  1.3.0~rc.2~dev202612141830.0123abc
  1.3.0~rc.2
  1.3.0
)
echo "== Debian order"
if command -v dpkg > /dev/null; then
  for ((i = 1; i < ${#order[@]}; i++)); do
    if dpkg --compare-versions "${order[i - 1]}" lt "${order[i]}"; then
      ok "${order[i - 1]} < ${order[i]}"
    else
      bad "${order[i - 1]} is not older than ${order[i]}"
    fi
  done
else
  echo "skipped: no dpkg"
fi
echo "== Arch order (the PKGBUILD drops ~ and -)"
if command -v vercmp > /dev/null; then
  for ((i = 1; i < ${#order[@]}; i++)); do
    older=${order[i - 1]//[~-]/}
    newer=${order[i]//[~-]/}
    if [ "$(vercmp "$older" "$newer")" -lt 0 ]; then
      ok "$older < $newer"
    else
      bad "$older is not older than $newer"
    fi
  done
else
  echo "skipped: no vercmp"
fi

[ "$failed" = 0 ] || {
  echo "FAILED" >&2
  exit 1
}
echo "all passed"
