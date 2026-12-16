#!/usr/bin/env bash
# Builds the Arch packages of the commit checked out in a folder, then
# installs, runs and removes them. Run it as root in a fresh container,
# never on a machine in use:
#
#   podman run --rm -v "$PWD:/src:ro" archlinux:base-devel \
#     /src/packaging/test/arch.sh /src
#
# Takes every package as of one day, so that a run can be repeated; raise
# the day together with the image in .github/workflows/packages.yml.
set -euo pipefail

day=2026/12/07
source=$(cd "${1:?usage: arch.sh <repository>}" && pwd)
here=$source/packaging/test
data=/var/lib/slotpilot

step() { echo; echo "== $*"; }
fail() {
  echo "FAILED: $*" >&2
  exit 1
}
[ "$(id -u)" = 0 ] || fail "needs root in a container"
[ ! -e "$data" ] || fail "$data exists: not a fresh container"

step "build"
echo "Server = https://archive.archlinux.org/repos/$day/\$repo/os/\$arch" \
  > /etc/pacman.d/mirrorlist
pacman -Syyuu --noconfirm --needed --noprogressbar \
  cargo git jq librsvg mdbook nodejs pnpm hicolor-icon-theme xdg-utils > /dev/null
useradd -m builder
git config --system --add safe.directory '*'
runuser -u builder -- git clone -q "$source" /home/builder/slotpilot
runuser -u builder -- bash -c 'cd ~/slotpilot/packaging/arch && makepkg --noconfirm'
[ -z "$(runuser -u builder -- git -C /home/builder/slotpilot status --porcelain)" ] ||
  fail "the build changed the checkout"

step "install"
pacman -U --noconfirm --noprogressbar /home/builder/slotpilot/packaging/arch/*.pkg.tar.*
grep -qw uucp <<< "$(id -nG slotpilot)" || fail "slotpilot is not in uucp"
[ ! -e /etc/systemd/system/multi-user.target.wants/slotpilot.service ] ||
  fail "the service is switched on"
systemd-analyze verify slotpilot.service
grep -q 'GROUP="slotpilot"' /usr/lib/udev/rules.d/70-slotpilot.rules || fail "wrong udev rule"
[ -s /usr/share/licenses/slotpilot/third-party/libheif-js-LICENSE.txt ] || fail "no notices"

step "run"
slotpilot-tray --version
install -d -o slotpilot -g slotpilot -m 750 "$data"
runuser -u slotpilot -- env SLOTPILOT_DATA_DIR="$data" SLOTPILOT_ADDR=127.0.0.1:18080 \
  slotpilot-server --no-browser &
"$here/smoke.sh" http://127.0.0.1:18080
pkill -TERM -x slotpilot-serve
wait %1

step "remove"
pacman -Rns --noconfirm slotpilot-desktop slotpilot | tee /tmp/removed
[ ! -e /usr/bin/slotpilot-server ] || fail "the service is still there"
[ -s "$data/slotpilot.db" ] || fail "the data is gone"
grep -q "$data" /tmp/removed || fail "does not say where the data is"

echo
echo "all fine"
