#!/usr/bin/env bash
# Builds the two Debian packages of a target from dist/stage/<target>/ (see
# packaging/build.sh) into dist/packages/:
#
#   slotpilot          the service, with a systemd unit (off at first)
#   slotpilot-desktop  the tray, its menu entry and icon
#
# They need the glibc the programs were built with, so build those on the
# oldest system to support (Ubuntu 22.04). Needs dpkg-dev and rsvg-convert;
# no root rights.
set -euo pipefail
cd "$(dirname "$0")/../.."

target=${1:?usage: packaging/debian/build.sh <target>}
case "$target" in
  x86_64-*) arch=amd64 ;;
  aarch64-*) arch=arm64 ;;
  *)
    echo "no Debian architecture for $target" >&2
    exit 2
    ;;
esac
version=$(packaging/version.sh debian)
file_version=$(packaging/version.sh file)
stage=dist/stage/$target
work=dist/debian-$arch
rm -rf "dist/debian-${arch:?}"
mkdir -p "$work/debian" dist/packages
# dpkg-shlibdeps wants to run in a source package.
printf 'Source: slotpilot\n\nPackage: slotpilot\nArchitecture: any\n' > "$work/debian/control"
export SOURCE_DATE_EPOCH
SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)

# The libraries a program needs, as a Depends list.
libraries() {
  (cd "$work" && dpkg-shlibdeps -O --ignore-missing-info "$1") |
    sed -n 's/^shlibs:Depends=//p'
}

# package <name> <folder with its files> <program>
package() {
  local name=$1 root=$2 program=$3 here=packaging/debian/$1 depends size script
  mkdir -p "$root/DEBIAN"
  install -Dm644 packaging/debian/copyright "$root/usr/share/doc/$name/copyright"
  printf '%s (%s) unstable; urgency=medium\n\n  * See https://github.com/element54/slotpilot/releases\n\n -- SlotPilot <https://github.com/element54/slotpilot>  %s\n' \
    slotpilot "$version" "$(LC_ALL=C date -u -R -d "@$SOURCE_DATE_EPOCH")" |
    gzip -9n > "$root/usr/share/doc/$name/changelog.gz"
  depends=$(libraries "$PWD/$root/usr/bin/$program")
  test -n "$depends"
  size=$(du -k -s --apparent-size --exclude=DEBIAN "$root" | cut -f1)
  sed -e "s|@VERSION@|$version|" -e "s|@ARCH@|$arch|" \
    -e "s|@LIBRARIES@|$depends|" -e "s|@SIZE@|$size|" \
    "$here/control" > "$root/DEBIAN/control"
  for script in postinst prerm postrm; do
    if [ -f "$here/$script" ]; then install -m755 "$here/$script" "$root/DEBIAN/"; fi
  done
  if [ -d "$root/etc" ]; then
    (cd "$root" && find etc -type f -printf '/%p\n' | sort) > "$root/DEBIAN/conffiles"
  fi
  (cd "$root" && find usr -type f -print0 | sort -z | xargs -0 md5sum) > "$root/DEBIAN/md5sums"
  chmod -R u=rwX,go=rX "$root"
  # xz: older versions of dpkg do not read what Ubuntu's uses by itself.
  dpkg-deb --root-owner-group -Zxz --build "$root" \
    "dist/packages/${name}_${file_version}_$arch.deb"
}

packaging/linux/install.sh service "$stage" "$work/slotpilot"
install -Dm644 packaging/linux/needrestart.conf \
  "$work/slotpilot/etc/needrestart/conf.d/slotpilot.conf"
package slotpilot "$work/slotpilot" slotpilot-server

packaging/linux/install.sh desktop "$stage" "$work/slotpilot-desktop"
package slotpilot-desktop "$work/slotpilot-desktop" slotpilot-tray
