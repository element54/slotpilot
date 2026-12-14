#!/usr/bin/env bash
# Builds the AppImage of a target from dist/stage/<target>/ (see
# packaging/build.sh): dist/packages/SlotPilot-<version>-<arch>.AppImage.
#
# An AppImage is a small program (the runtime) with a squashfs image behind
# it, which it mounts (FUSE) and starts AppRun from. The runtime holds the
# mount as long as a process has the pipe open that AppRun inherits. The
# service inherits it from the tray, so it can still shut down in order when
# the tray crashed. Needs mksquashfs and rsvg-convert.
set -euo pipefail
cd "$(dirname "$0")/../.."

target=${1:?usage: packaging/appimage/build.sh <target>}
arch=${target%%-*}
# https://github.com/AppImage/type2-runtime; its licence is in
# runtime-LICENSE.txt, to be renewed with the version.
runtime_version=20251108
case "$arch" in
  x86_64) sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64) sha256=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *)
    echo "no AppImage runtime for $target" >&2
    exit 2
    ;;
esac
runtime=$(packaging/fetch.sh "appimage-runtime-$runtime_version-$arch" "$sha256" \
  "https://github.com/AppImage/type2-runtime/releases/download/$runtime_version/runtime-$arch")

stage=dist/stage/$target
root=dist/appimage-$arch
rm -rf "dist/appimage-${arch:?}"
mkdir -p "$root/usr/bin" dist/packages
install -m755 packaging/appimage/AppRun "$root/AppRun"
install -m755 "$stage/slotpilot-server" "$root/usr/bin/"
packaging/linux/install.sh desktop "$stage" "$root"
doc=$root/usr/share/doc/slotpilot
install -Dm644 -t "$doc" "$stage/LICENSE" "$stage/README.md"
install -Dm644 -t "$doc/third-party" "$stage"/third-party/*
install -Dm644 packaging/appimage/runtime-LICENSE.txt \
  "$doc/third-party/appimage-runtime-LICENSE.txt"
# What programs that show or install AppImages look for.
cp "$root/usr/share/applications/slotpilot-tray.desktop" "$root/"
echo "X-AppImage-Version=$(packaging/version.sh file)" >> "$root/slotpilot-tray.desktop"
cp "$root/usr/share/icons/hicolor/256x256/apps/slotpilot.png" "$root/"
ln -s slotpilot.png "$root/.DirIcon"

image=$PWD/dist/packages/SlotPilot-$(packaging/version.sh file)-$arch.AppImage
rm -f "$image" "$root.squashfs"
mksquashfs "$root" "$root.squashfs" -root-owned -noappend -quiet -no-progress \
  -comp zstd -Xcompression-level 19 -mkfs-time "$(git log -1 --format=%ct)"
cat "$runtime" "$root.squashfs" > "$image"
chmod 755 "$image"
rm -f "$root.squashfs"
