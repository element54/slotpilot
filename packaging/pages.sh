#!/usr/bin/env bash
# The online docs on GitHub Pages (https://element54.github.io/slotpilot/,
# from the branch gh-pages): the handbook and the API reference of main at
# dev/, of each release at v<major>.<minor>/ and of the newest release at
# latest/. The pages workflow (.github/workflows/pages.yml) runs it; all of
# it also runs by hand.
#
#   packaging/pages.sh build <dev|vX.Y.Z> <out-dir>
#     Builds the folders to publish into <out-dir>: dev/, or for a tag
#     vX.Y/ and, unless it is a pre-release (v1.0.0-rc.1), latest/. Each
#     holds the handbook, built with its own site-url and the files of
#     docs/user/online/ (dev/ also with the notice of the development
#     version), and api/: Swagger UI, the same as the service's /api/docs,
#     with this commit's schemas/openapi.json. A tag's folders also hold
#     version.txt.
#   packaging/pages.sh install <out-dir> <site-dir>
#     Puts those folders into <site-dir> (the files of gh-pages), each
#     replacing the one there, and leaves the others alone; latest/ only if
#     its version is not older than the one there. Then writes the root's
#     index.html, which leads to latest/ (dev/ while there is no release),
#     its 404.html and .nojekyll.
#   packaging/pages.sh publish <out-dir> <message>
#     Installs them into the files of gh-pages on the remote origin (made
#     anew while there is none) and pushes the result as gh-pages' only
#     commit, so the branch does not grow with every push to main. Tries
#     again when someone else pushed meanwhile. Needs a Git identity.
#
# PAGES_BASE is the path the site is served at, by default /slotpilot/;
# PAGES_REMOTE the remote to publish to, by default origin.
#
# Needs mdbook (the version packaging/check-mdbook.sh wants), curl,
# sha256sum, tar and unzip.
set -euo pipefail

usage() {
  echo "usage: packaging/pages.sh build <dev|vX.Y.Z> <out-dir>" >&2
  echo "       packaging/pages.sh install <out-dir> <site-dir>" >&2
  echo "       packaging/pages.sh publish <out-dir> <message>" >&2
  exit 2
}

# An absolute path of a folder, made if missing.
absolute() { mkdir -p "$1" && (cd "$1" && pwd); }

repo=$(cd "$(dirname "$0")/.." && pwd)
base=${PAGES_BASE:-/slotpilot/}

# Swagger UI's files, from the same crate the service embeds them from
# (utoipa-swagger-ui-vendored, its version and checksum in Cargo.lock),
# unpacked into $1.
swagger_ui() {
  local dest=$1 lock version checksum crate zip top
  lock=$(awk '/^\[\[package\]\]/ { found = 0 }
              /^name = "utoipa-swagger-ui-vendored"$/ { found = 1 }
              found && /^(version|checksum) = / { gsub(/"/, "", $3); print $3 }' \
    "$repo/Cargo.lock")
  version=$(sed -n 1p <<< "$lock") checksum=$(sed -n 2p <<< "$lock")
  test -n "$version" && test -n "$checksum" || {
    echo "no utoipa-swagger-ui-vendored in Cargo.lock" >&2
    exit 1
  }
  crate=$("$repo/packaging/fetch.sh" "utoipa-swagger-ui-vendored-$version.crate" "$checksum" \
    "https://static.crates.io/crates/utoipa-swagger-ui-vendored/utoipa-swagger-ui-vendored-$version.crate")
  mkdir -p "$tmp/crate"
  tar -xzf "$crate" -C "$tmp/crate" --wildcards '*/res/*.zip'
  # sed, not head, reads all: no broken pipe that pipefail would stop at.
  zip=$(find "$tmp/crate" -name '*.zip' | sed -n 1p)
  top=$(unzip -Z1 "$zip" | sed -n '1s,/.*,,p')
  # The notices of the libraries bundled in it are checked in for one
  # version, as the server's build script checks too.
  if [ "swagger-ui-$(cat "$repo/crates/slotpilot-server/third-party/swagger-ui/VERSION")" != "$top" ]; then
    echo "Swagger UI is $top, but the notices in crates/slotpilot-server/third-party/swagger-ui/ are of another version" >&2
    exit 1
  fi
  mkdir -p "$dest"
  unzip -q -j "$zip" -d "$dest" \
    "$top/dist/index.html" "$top/dist/index.css" "$top/dist/swagger-ui.css" \
    "$top/dist/swagger-ui-bundle.js" "$top/dist/swagger-ui-standalone-preset.js" \
    "$top/dist/favicon-16x16.png" "$top/dist/favicon-32x32.png" \
    "$top/LICENSE" "$top/NOTICE"
  cp "$repo"/crates/slotpilot-server/third-party/swagger-ui/*.LICENSE.txt "$dest/"
  cp "$repo/docs/user/online/swagger-initializer.js" "$dest/"
}

# One folder: the handbook with its site-url, and api/.
build_folder() {
  local folder=$1 version=$2 dest=$out/$1
  local js='[]'
  [ "$folder" = dev ] && js='["online/dev-notice.js"]'
  rm -rf "${dest:?}"
  MDBOOK_OUTPUT__HTML__SITE_URL="$base$folder/" \
    MDBOOK_OUTPUT__HTML__ADDITIONAL_CSS='["css/gallery.css", "online/online.css"]' \
    MDBOOK_OUTPUT__HTML__ADDITIONAL_JS="$js" \
    mdbook build "$repo/docs/user" -d "$dest"
  swagger_ui "$dest/api"
  cp "$repo/schemas/openapi.json" "$dest/api/"
  if [ -n "$version" ]; then echo "$version" > "$dest/version.txt"; fi
}

build() {
  local target=$1
  if [ "$target" = dev ]; then
    build_folder dev ""
  elif [[ $target =~ ^v([0-9]+)\.([0-9]+)\.[0-9]+(-.+)?$ ]]; then
    local minor=v${BASH_REMATCH[1]}.${BASH_REMATCH[2]} pre=${BASH_REMATCH[3]}
    build_folder "$minor" "${target#v}"
    # A pre-release never becomes latest/.
    if [ -z "$pre" ]; then build_folder latest "${target#v}"; fi
  else
    usage
  fi
}

install_into() {
  local site=$1 dir folder new old home
  for dir in "$out"/*/; do
    folder=$(basename "$dir")
    [[ $folder =~ ^(dev|latest|v[0-9]+\.[0-9]+)$ ]] || {
      echo "$folder is not a folder to publish" >&2
      exit 1
    }
    if [ "$folder" = latest ] && [ -f "$site/latest/version.txt" ]; then
      new=$(cat "$dir/version.txt") old=$(cat "$site/latest/version.txt")
      if [ "$(printf '%s\n%s\n' "$old" "$new" | sort -V | tail -n 1)" != "$new" ]; then
        echo "latest/ stays at $old, newer than $new"
        continue
      fi
    fi
    rm -rf "${site:?}/${folder:?}"
    cp -R "$dir" "$site/$folder"
  done

  home=dev
  if [ -f "$site/latest/index.html" ]; then home=latest; fi
  cat > "$site/index.html" << EOF
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>SlotPilot Handbook</title>
<meta http-equiv="refresh" content="0; url=$home/">
<link rel="canonical" href="$home/">
</head>
<body>
<p>The SlotPilot Handbook is at <a href="$home/">$home/</a>.</p>
</body>
</html>
EOF
  # Its links go to that folder (the base address it was built with).
  cp "$site/$home/404.html" "$site/404.html"
  # Served as they are, also folders and files that start with "_".
  touch "$site/.nojekyll"
}

publish() {
  local message=$1 remote=${PAGES_REMOTE:-origin} git_dir site old tree commit attempt status
  git_dir=$(git -C "$repo" rev-parse --absolute-git-dir)
  site=$tmp/site
  # The files of gh-pages in a folder of their own, with an index of their
  # own: the checkout this runs in stays as it is.
  pages_git() {
    GIT_INDEX_FILE=$tmp/index git --git-dir="$git_dir" --work-tree="$site" -C "$site" "$@"
  }
  for attempt in 1 2 3 4 5; do
    rm -rf "${site:?}" "$tmp/index"
    mkdir -p "$site"
    old=
    status=0
    git -C "$repo" ls-remote --exit-code --heads "$remote" gh-pages > /dev/null || status=$?
    case "$status" in
      0)
        git -C "$repo" fetch -q --depth 1 "$remote" refs/heads/gh-pages
        old=$(git -C "$repo" rev-parse FETCH_HEAD)
        pages_git checkout -q "$old" -- .
        ;;
      2) echo "no gh-pages on $remote yet: making it" ;;
      *) exit "$status" ;;
    esac
    install_into "$site"
    pages_git add -A
    tree=$(pages_git write-tree)
    if [ -n "$old" ] && [ "$tree" = "$(git -C "$repo" rev-parse "$old^{tree}")" ]; then
      echo "gh-pages has all of it already"
      return
    fi
    commit=$(git -C "$repo" commit-tree "$tree" -m "$message")
    # Only over the commit this started from (none: only if still none).
    if git -C "$repo" push -q --force-with-lease="refs/heads/gh-pages:$old" \
      "$remote" "$commit:refs/heads/gh-pages"; then
      echo "published $commit to gh-pages"
      return
    fi
    echo "gh-pages changed meanwhile: trying again ($attempt)" >&2
    sleep $((attempt * 5))
  done
  echo "could not publish to gh-pages" >&2
  exit 1
}

[ $# -eq 3 ] || usage
command=$1
tmp=$(mktemp -d)
trap 'rm -rf "${tmp:?}"' EXIT
case "$command" in
  build)
    out=$(absolute "$3")
    build "$2"
    ;;
  install)
    out=$(absolute "$2")
    install_into "$(absolute "$3")"
    ;;
  publish)
    out=$(absolute "$2")
    publish "$3"
    ;;
  *) usage ;;
esac
