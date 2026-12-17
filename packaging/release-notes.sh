#!/usr/bin/env bash
# Prints the release notes of a version: its section of CHANGELOG.md
# without the heading, as the release workflow publishes them on GitHub.
#
#   packaging/release-notes.sh 1.2.3
#   packaging/release-notes.sh 1.3.0-rc.1
#
# Fails if CHANGELOG.md has no section for the version, i.e. if it was not
# made with `git-cliff --tag v<version> -o CHANGELOG.md` before tagging.
set -euo pipefail
cd "$(dirname "$0")/.."

version=${1:?usage: packaging/release-notes.sh <version>}

# From the line after "## [<version>]" to the next section or the link
# definitions at the end, without the blank lines around it.
notes=$(awk -v heading="## [$version]" '
  index($0, heading) == 1 && (length($0) == length(heading) || substr($0, length(heading) + 1, 1) == " ") {
    found = 1
    next
  }
  found && (/^## \[/ || /^\[[^]]+\]: /) { exit }
  found { print }
' CHANGELOG.md | sed -e '/./,$!d')

if [ -z "$notes" ]; then
  echo "CHANGELOG.md has no section for $version; run git-cliff --tag v$version -o CHANGELOG.md" >&2
  exit 1
fi
printf '%s\n' "$notes"
