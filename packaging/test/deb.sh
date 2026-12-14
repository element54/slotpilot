#!/usr/bin/env bash
# Installs, runs, upgrades and removes the Debian packages in a folder. Run
# it as root in a fresh container, never on a machine in use:
#
#   podman run --rm -v "$PWD:/src:ro" debian:12 \
#     /src/packaging/test/deb.sh /src/dist/packages
#
# The systemd unit is tested by systemd.sh.
set -euo pipefail

packages=$(cd "${1:?usage: deb.sh <folder with the packages>}" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
arch=$(dpkg --print-architecture)
export DEBIAN_FRONTEND=noninteractive
data=/var/lib/slotpilot
wants=/etc/systemd/system/multi-user.target.wants/slotpilot.service

step() { echo; echo "== $*"; }
fail() {
  echo "FAILED: $*" >&2
  exit 1
}
[ "$(id -u)" = 0 ] || fail "needs root in a container"
[ ! -e "$data" ] || fail "$data exists: not a fresh container"

work=$(mktemp -d)
chmod 755 "$work"
mkdir "$work/new"
cp "$packages"/slotpilot{,-desktop}_*_"$arch".deb "$work/"
for deb in "$work"/*.deb; do "$here/newer-deb.sh" "$deb" "$work/new"; done

step "install the service"
apt-get update -qq
apt-get install -y -qq --no-install-recommends curl procps > /dev/null
apt-get install -y -qq --no-install-recommends "$work"/slotpilot_*.deb
[ ! -e "$wants" ] || fail "the service is switched on"
for group in dialout plugdev; do
  grep -qw "$group" <<< "$(id -nG slotpilot)" || fail "slotpilot is not in $group"
done
[ -s /usr/share/doc/slotpilot/copyright ] || fail "no copyright file"
grep -q third-party/libheif-js-LICENSE.txt <<< "$(dpkg -L slotpilot)" || fail "no notices"
slotpilot-server help > /dev/null

step "run the service as its user"
install -d -o slotpilot -g slotpilot -m 750 "$data"
runuser -u slotpilot -- env SLOTPILOT_DATA_DIR="$data" SLOTPILOT_ADDR=127.0.0.1:18080 \
  slotpilot-server --no-browser &
"$here/smoke.sh" http://127.0.0.1:18080
pkill -TERM -x slotpilot-serve
wait %1
[ -s "$data/slotpilot.db" ] || fail "no database"

step "install the desktop package"
apt-get install -y -qq --no-install-recommends "$work"/slotpilot-desktop_*.deb
slotpilot-tray --version
[ -s /usr/share/applications/slotpilot-tray.desktop ] || fail "no menu entry"
[ -s /usr/share/icons/hicolor/scalable/apps/slotpilot.svg ] || fail "no icon"

step "run the tray, without a desktop"
useradd -m anna
tray() {
  runuser -u anna -- env XDG_CONFIG_HOME=/home/anna/config SLOTPILOT_ADDR=127.0.0.1:18081 \
    slotpilot-tray "$@"
}
tray --autostart &
"$here/smoke.sh" http://127.0.0.1:18081
tray --quit
wait %1 || true
! pgrep -x slotpilot-serve || fail "the service outlived the tray"
[ -s /home/anna/config/slotpilot/slotpilot.db ] || fail "no data of the user"
[ ! -e /home/anna/config/autostart ] || fail "autostart was switched on"

step "upgrade"
echo "SLOTPILOT_ADDR=127.0.0.1:18080" >> /etc/default/slotpilot
before=$(md5sum "$data/slotpilot.db")
apt-get install -y -qq --no-install-recommends "$work"/new/*.deb
[ "$(dpkg-query -W -f '${Version}' slotpilot)" = 9999 ] || fail "not upgraded"
grep -q 127.0.0.1:18080 /etc/default/slotpilot || fail "the settings are gone"
[ "$(md5sum "$data/slotpilot.db")" = "$before" ] || fail "the data changed"
[ ! -e "$wants" ] || fail "the service is switched on"

step "remove"
apt-get remove -y -qq slotpilot-desktop slotpilot
[ ! -e /usr/bin/slotpilot-server ] || fail "the service is still there"
[ -s "$data/slotpilot.db" ] || fail "the data is gone"
[ -e /etc/default/slotpilot ] || fail "the settings are gone"

step "purge"
apt-get purge -y -qq slotpilot | tee "$work/purge"
grep -q "$data" "$work/purge" || fail "does not say where the data is"
[ -s "$data/slotpilot.db" ] || fail "the data is gone"
[ ! -e /etc/default/slotpilot ] || fail "the settings are still there"
getent passwd slotpilot > /dev/null || fail "the data has no owner any more"

step "install and purge without data"
rm -r "$data"
apt-get install -y -qq --no-install-recommends "$work"/slotpilot_*.deb
apt-get purge -y -qq slotpilot
! getent passwd slotpilot || fail "the user is still there"

echo
echo "all fine"
