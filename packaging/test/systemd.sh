#!/usr/bin/env bash
# Runs the installed Debian package as a system service: start, restart and
# stop on the service page, speech, devices, an upgrade while it runs, and
# the removal. Run it as root on a throwaway system with systemd (a virtual
# machine, or a container started with its init), never on a machine in use:
#
#   packaging/test/systemd.sh <folder with the packages>
set -euo pipefail

packages=$(cd "${1:?usage: systemd.sh <folder with the packages>}" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
arch=$(dpkg --print-architecture)
export DEBIAN_FRONTEND=noninteractive
url=http://127.0.0.1:18080
data=/var/lib/slotpilot

step() { echo; echo "== $*"; }
fail() {
  echo "FAILED: $*" >&2
  systemctl status --no-pager --full slotpilot || true
  journalctl --no-pager -u slotpilot -n 50 || true
  exit 1
}
pid() { systemctl show -P MainPID slotpilot; }
active() { systemctl --quiet is-active slotpilot; }
[ "$(id -u)" = 0 ] || fail "needs root"
[ ! -e "$data" ] || fail "$data exists: not a throwaway system"

work=$(mktemp -d)
chmod 755 "$work"
mkdir "$work/new"
cp "$packages"/slotpilot_*_"$arch".deb "$work/"
"$here/newer-deb.sh" "$work"/slotpilot_*.deb "$work/new"

step "install"
apt-get update -qq
apt-get install -y -qq --no-install-recommends curl espeak-ng "$work"/slotpilot_*.deb
! active || fail "started by the installation"
! systemctl --quiet is-enabled slotpilot || fail "switched on by the installation"
systemd-analyze verify slotpilot.service

step "start"
echo "SLOTPILOT_ADDR=127.0.0.1:18080" >> /etc/default/slotpilot
# A serial port to open from within the unit, if this machine has one. Only
# "Operation not permitted" means that the unit keeps devices away; one
# without hardware behind it gives an I/O error.
mkdir -p /run/systemd/system/slotpilot.service.d
cat > /run/systemd/system/slotpilot.service.d/test.conf << 'EOF'
[Service]
ExecStartPre=/bin/sh -c 'for d in /dev/ttyS0 /dev/ttyAMA0 /dev/gpiochip0; do [ -e $$d ] || continue; ls -l $$d; (: <> $$d) 2>&1 | grep -i "operation not permitted" && exit 1; done; exit 0'
EOF
systemctl daemon-reload
systemctl enable --now slotpilot
"$here/smoke.sh" "$url" || fail "does not answer"
echo "devices opened from within the unit:"
journalctl --no-pager -o cat -u slotpilot | grep ' /dev/' || echo "none on this machine"
[ "$(stat -c %U "/proc/$(pid)")" = slotpilot ] || fail "runs as another user"
[ "$(stat -c %U:%a "$data")" = slotpilot:750 ] || fail "wrong rights of $data"
[ -s "$data/slotpilot.db" ] || fail "no database"
systemd-analyze security --no-pager slotpilot.service | tail -n 1

step "speech"
curl -fsS -G --data-urlencode "text=Final lap" -d lang=en "$url/api/speech" -o "$work/speech" ||
  fail "does not speak"
[ "$(head -c 4 "$work/speech")" = RIFF ] || fail "no sound"

api() { curl -fsS -b "$work/cookies" -c "$work/cookies" "$@"; }
api -H 'Content-Type: application/json' -d '{"name":"anna","password":"correct horse"}' \
  -o /dev/null "$url/api/setup"

step "restart on the service page"
before=$(pid)
api -X POST "$url/api/service/restart"
for _ in $(seq 1 60); do
  now=$(pid)
  if [ "$now" != 0 ] && [ "$now" != "$before" ]; then break; fi
  sleep 0.5
done
[ "$(pid)" != "$before" ] && [ "$(pid)" != 0 ] || fail "not restarted"
"$here/smoke.sh" "$url"

step "stop on the service page"
api -X POST "$url/api/service/stop"
for _ in $(seq 1 60); do
  if ! active; then break; fi
  sleep 0.5
done
# Longer than RestartSec.
sleep 5
! active || fail "started again after a stop"
! systemctl --quiet is-failed slotpilot || fail "a stop counts as a failure"

step "a crash"
systemctl start slotpilot
"$here/smoke.sh" "$url"
before=$(pid)
kill -KILL "$before"
sleep 4
"$here/smoke.sh" "$url"
[ "$(pid)" != "$before" ] || fail "the same process"

step "upgrade while it runs"
before=$(pid)
apt-get install -y -qq --no-install-recommends "$work"/new/slotpilot_*.deb | tee "$work/upgrade"
grep -q "systemctl restart slotpilot" "$work/upgrade" || fail "does not say what to do"
[ "$(pid)" = "$before" ] || fail "restarted by the upgrade"
"$here/smoke.sh" "$url"
systemctl --quiet is-enabled slotpilot || fail "switched off by the upgrade"
systemctl restart slotpilot
"$here/smoke.sh" "$url"

step "reset a password"
runuser -u slotpilot -- env SLOTPILOT_DATA_DIR="$data" slotpilot-server reset-password anna

step "purge"
apt-get purge -y -qq slotpilot | tee "$work/purge"
! active || fail "still runs"
[ ! -e /etc/systemd/system/multi-user.target.wants/slotpilot.service ] || fail "still switched on"
! pgrep -f /usr/bin/slotpilot-server || fail "still runs"
[ -s "$data/slotpilot.db" ] || fail "the data is gone"
grep -q "$data" "$work/purge" || fail "does not say where the data is"
rm -r /run/systemd/system/slotpilot.service.d

echo
echo "all fine"
