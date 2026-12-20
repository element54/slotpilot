#!/usr/bin/env bash
# Builds the service with the browser UI and the handbook inside and the
# tray for a target, and puts what every package carries into
# dist/stage/<target>/: both programs, the licence, the README and the
# third-party notices. The other scripts make archives and packages from that
# folder.
#
#   pnpm --dir ui install && pnpm --dir ui build
#   packaging/check-mdbook.sh && mdbook build docs/user
#   packaging/build.sh x86_64-unknown-linux-gnu
#
# Needs jq. Runs in bash on Linux, macOS and Windows (Git Bash).
set -euo pipefail
cd "$(dirname "$0")/.."

target=${1:?usage: packaging/build.sh <target>}
test -f ui/dist/index.html || {
  echo "no UI in ui/dist: run pnpm --dir ui build first" >&2
  exit 1
}
# A release build without them only warns; a package must not go out so.
test -f docs/user/book/index.html || {
  echo "no handbook in docs/user/book: run mdbook build docs/user first" >&2
  exit 1
}
# The book does not say which mdBook built it; the one on the path, if any,
# must be the version whose files' licences go into the package.
if command -v mdbook > /dev/null; then packaging/check-mdbook.sh; fi

case "$target" in
  *windows-msvc)
    # With the C runtime inside: Windows does not come with its DLLs.
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
    ;;
  *apple-darwin)
    # As in packaging/macos/Info.plist.
    export MACOSX_DEPLOYMENT_TARGET=11.0
    ;;
esac

# The build script lists the licences of the crates of the service and the
# tray with `cargo metadata --offline`, which needs every crate of the
# workspace, not only those built here.
cargo fetch --locked
# A package must not go out without them: the build fails instead of
# warning when the list cannot be made.
export SLOTPILOT_REQUIRE_LICENSES=1
mkdir -p dist
cargo build --release --locked -p slotpilot-server -p slotpilot-tray --target "$target" \
  --message-format=json-render-diagnostics > "dist/build-$target.json"

# The build script's folder holds licences of what the service carries
# without a crate of its own (Swagger UI, what mdBook put into the handbook).
out_dir=$(jq -r 'select(.reason == "build-script-executed"
                         and (.package_id | test("/slotpilot-server#"))) | .out_dir' \
  "dist/build-$target.json" | tr -d '\r' | tail -n 1)
if command -v cygpath > /dev/null; then out_dir=$(cygpath -u "$out_dir"); fi
test -d "$out_dir/third-party"

stage=dist/stage/$target
rm -rf "dist/stage/${target:?}"
mkdir -p "$stage/third-party"
suffix=
case "$target" in *windows*) suffix=.exe ;; esac
for program in slotpilot-server slotpilot-tray; do
  cp "${CARGO_TARGET_DIR:-target}/$target/release/$program$suffix" "$stage/"
done
cp LICENSE README.md "$stage/"
# The HEIC decoder in the UI is LGPL-3.0; its licence travels with it, and
# libheif's own file with the GNU GPL the LGPL builds on.
cp ui/node_modules/libheif-js/LICENSE "$stage/third-party/libheif-js-LICENSE.txt"
cp ui/node_modules/libheif-js/libheif/LICENSE "$stage/third-party/libheif-LICENSE.txt"
# The UI's icons are Lucide (ISC, some MIT); their notice travels too.
cp ui/node_modules/@lucide/svelte/LICENSE "$stage/third-party/lucide-LICENSE.txt"
# Swagger UI (Apache-2.0), built in for the API docs: its licence and
# notice, taken from its sources by the build script, and the notices of the
# libraries bundled in it, checked in under
# crates/slotpilot-server/third-party/swagger-ui/. And the handbook's
# (handbook-*): mdBook's theme, scripts, icons and fonts, checked in under
# crates/slotpilot-server/third-party/mdbook/.
cp "$out_dir"/third-party/* "$stage/third-party/"
echo "$stage"
