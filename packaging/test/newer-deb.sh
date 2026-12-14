#!/usr/bin/env bash
# Makes a package of a higher version out of a Debian package, to try an
# upgrade with: packaging/test/newer-deb.sh <package.deb> <folder for it>
set -euo pipefail

deb=${1:?} out=${2:?}
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
dpkg-deb -R "$deb" "$work/root"
version=$(dpkg-deb -f "$deb" Version)
sed -i "s|$version|9999|" "$work/root/DEBIAN/control"
dpkg-deb --root-owner-group -Zxz --build "$work/root" "$out/$(basename "$deb")" > /dev/null
