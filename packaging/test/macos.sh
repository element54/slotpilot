#!/usr/bin/env bash
# Opens a disk image, checks SlotPilot.app in it, copies it out and runs it
# with scratch folders: packaging/test/macos.sh dist/packages/SlotPilot-….dmg
#
# What needs eyes is not tested: Gatekeeper's question, the icon in the menu
# bar, the question for Bluetooth.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
image=${1:?usage: macos.sh <disk image>}
work=$(mktemp -d)
volume=$work/volume
app=$work/SlotPilot.app
programs=$app/Contents/MacOS
export SLOTPILOT_DATA_DIR=$work/data SLOTPILOT_ADDR=127.0.0.1:18086
url=http://$SLOTPILOT_ADDR
agent=$HOME/Library/LaunchAgents/io.github.element54.slotpilot.plist

step() { echo; echo "== $*"; }
fail() {
  echo "FAILED: $*" >&2
  tail -n 40 "$SLOTPILOT_DATA_DIR"/logs/* >&2 || true
  exit 1
}
cleanup() {
  "$programs/slotpilot-tray" --quit > /dev/null 2>&1 || true
  hdiutil detach "$volume" > /dev/null 2>&1 || true
  rm -rf "${work:?}"
}
trap cleanup EXIT
plist() { plutil -extract "$1" raw -o - "$app/Contents/Info.plist"; }
nothing_runs() { ! pgrep -f "$programs/slotpilot-" > /dev/null; }
wait_for_end() { # <seconds>
  for _ in $(seq 1 $(($1 * 2))); do
    if nothing_runs; then return 0; fi
    sleep 0.5
  done
  return 1
}

step "the disk image"
hdiutil verify "$image" > /dev/null
hdiutil attach -nobrowse -readonly -mountpoint "$volume" "$image" > /dev/null
[ "$(readlink "$volume/Applications")" = /Applications ] || fail "no folder to drag it to"
ditto "$volume/SlotPilot.app" "$app"
hdiutil detach "$volume" > /dev/null

step "the app"
plutil -lint "$app/Contents/Info.plist"
[ "$(plist CFBundleIdentifier)" = io.github.element54.slotpilot ] || fail "wrong identifier"
[ "$(plist CFBundleExecutable)" = slotpilot-tray ] || fail "wrong program"
[ "$(plist LSUIElement)" = true ] || fail "would show in the Dock"
for key in NSBluetoothAlwaysUsageDescription NSLocalNetworkUsageDescription; do
  [ -n "$(plist "$key")" ] || fail "no $key"
  grep -q "\"$key\"" "$app/Contents/Resources/de.lproj/InfoPlist.strings" || fail "no German $key"
done
version=$(plist CFBundleShortVersionString)
[ "$("$programs/slotpilot-tray" --version)" = "slotpilot-tray $version" ] || fail "wrong version"
[ -s "$app/Contents/Resources/$(plist CFBundleIconFile).icns" ] || fail "no icon"
[ -s "$app/Contents/Resources/LICENSE" ] || fail "no licence"
[ -s "$app/Contents/Resources/third-party/libheif-js-LICENSE.txt" ] || fail "no notices"
codesign --verify --deep --strict --verbose=2 "$app"
codesign --display --verbose=2 "$app" 2>&1 | grep -E 'Identifier|Signature'
for program in slotpilot-tray slotpilot-server; do
  codesign --verify --strict "$programs/$program"
  echo "$program: $(lipo -archs "$programs/$program"), from macOS" \
    "$(otool -l "$programs/$program" | awk '/minos|LC_VERSION_MIN_MACOSX/ {f=1} f && /minos|version/ {print $2; exit}')"
  # Only what comes with macOS.
  if otool -L "$programs/$program" | tail -n +2 | grep -v -E '^\s+(/usr/lib|/System)/'; then
    fail "$program needs a library macOS does not have"
  fi
done

step "open it"
open -n --env "SLOTPILOT_DATA_DIR=$SLOTPILOT_DATA_DIR" --env "SLOTPILOT_ADDR=$SLOTPILOT_ADDR" \
  "$app" --args --autostart
"$here/smoke.sh" "$url" || fail "does not answer"
pgrep -fl "$programs/slotpilot-server" || fail "another service answers"
[ ! -e "$agent" ] || fail "autostart was switched on"

step "quit"
"$programs/slotpilot-tray" --quit
wait_for_end 5 || fail "still runs"

step "a crash of the tray"
"$programs/slotpilot-tray" --autostart &
"$here/smoke.sh" "$url"
kill -KILL "$!"
wait_for_end 25 || fail "the service outlived the tray"

echo
echo "all fine"
