#!/usr/bin/env bash
# Runs an AppImage with scratch folders: mounted and unpacked, the tray with
# its service, what happens to the service when the tray crashes, and the
# programs' own options.
#
#   packaging/test/appimage.sh dist/packages/SlotPilot-….AppImage
#
# Needs FUSE (/dev/fuse and fusermount3). Touches nothing of the user's.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
given=${1:?usage: appimage.sh <AppImage>}
work=$(mktemp -d)
# A place whose name needs care.
image="$work/My Slot Pilot.AppImage"
cp "$given" "$image"
chmod +x "$image"
export XDG_CONFIG_HOME=$work/config SLOTPILOT_DATA_DIR=$work/data
export SLOTPILOT_ADDR=127.0.0.1:18082
url=http://$SLOTPILOT_ADDR

step() { echo; echo "== $*"; }
fail() {
  echo "FAILED: $*" >&2
  tail -n 40 "$SLOTPILOT_DATA_DIR"/logs/* >&2 || true
  exit 1
}
cleanup() {
  "$image" --quit > /dev/null 2>&1 || true
  rm -rf "${work:?}"
}
trap cleanup EXIT
# The programs of this AppImage, by their data folder.
ours() {
  local pid
  for pid in $(pgrep -x "$1" || true); do
    if grep -qzxF "SLOTPILOT_DATA_DIR=$SLOTPILOT_DATA_DIR" "/proc/$pid/environ" 2> /dev/null; then
      echo "$pid"
    fi
  done
}
wait_for() { # <seconds> <command…>
  local tries=$(($1 * 10))
  shift
  for _ in $(seq 1 "$tries"); do
    if "$@"; then return 0; fi
    sleep 0.1
  done
  return 1
}
# The runtime names the folder after the start of the file's name.
mounts() { grep -c '/\.mount_My.040Slo' /proc/self/mounts || true; }
nothing_runs() { [ -z "$(ours slotpilot-tray)$(ours slotpilot-serve)" ]; }
unmounted() { [ "$(mounts)" = 0 ]; }

step "options"
"$image" --version
"$image" slotpilot-server help > /dev/null
wait_for 10 unmounted || fail "still mounted"

step "the tray starts the service"
"$image" --autostart &
"$here/smoke.sh" "$url" || fail "does not answer"
tray=$(ours slotpilot-tray)
server=$(ours slotpilot-serve)
[ -n "$tray" ] && [ -n "$server" ] || fail "not both run"
[ "$(mounts)" = 1 ] || fail "not mounted once: $(mounts)"
folder=$(dirname "$(readlink "/proc/$server/exe")")
[ "$(dirname "$(readlink "/proc/$tray/exe")")" = "$folder" ] || fail "the wrong service"
! grep -qz '^LD_LIBRARY_PATH=.*mount' "/proc/$server/environ" ||
  fail "a library path of the image"
[ ! -e "$XDG_CONFIG_HOME/autostart" ] || fail "autostart was switched on"

step "quit"
"$image" --quit
wait_for 5 nothing_runs || fail "still runs"
wait_for 10 unmounted || fail "still mounted"
grep -q "not running" <<< "$("$image" --quit)" || fail "no word that it does not run"

step "a crash of the tray"
"$image" --autostart &
"$here/smoke.sh" "$url"
tray=$(ours slotpilot-tray)
server=$(ours slotpilot-serve)
# A request whose body never comes holds up the service's end for a few
# seconds; the image has to stay mounted for it.
exec 9<> "/dev/tcp/${SLOTPILOT_ADDR%:*}/${SLOTPILOT_ADDR#*:}"
printf 'POST /api/login HTTP/1.1\r\nHost: %s\r\nContent-Type: application/json\r\nContent-Length: 99\r\n\r\n{' \
  "$SLOTPILOT_ADDR" >&9
sleep 0.5
kill -KILL "$tray"
sleep 2
[ "$(ours slotpilot-serve)" = "$server" ] || fail "the service did not take its time"
[ "$(mounts)" = 1 ] || fail "unmounted below the service"
wait_for 25 nothing_runs || fail "the service outlived the tray"
log=$(cat "$SLOTPILOT_DATA_DIR"/logs/slotpilot.*.log | tail -n 20)
grep -q "the program that started the service is gone" <<< "$log" ||
  fail "the service did not notice"
errors=$SLOTPILOT_DATA_DIR/logs/service-errors.txt
! grep -iE 'panick|bus error' "$errors" || fail "did not end in order"
exec 9>&-
wait_for 10 unmounted || fail "still mounted"

step "unpacked"
(cd "$work" && "$image" --appimage-extract > /dev/null)
root=$work/squashfs-root
[ -s "$root/usr/share/doc/slotpilot/third-party/libheif-js-LICENSE.txt" ] || fail "no notices"
[ -s "$root/usr/share/doc/slotpilot/LICENSE" ] || fail "no licence"
[ -s "$root/slotpilot-tray.desktop" ] && [ -s "$root/slotpilot.png" ] || fail "no menu entry"
"$root/AppRun" --autostart &
"$here/smoke.sh" "$url"
"$root/AppRun" --quit
wait_for 5 nothing_runs || fail "still runs"

echo
echo "all fine"
