#!/usr/bin/env bash
# Builds SlotPilot.app of a target from dist/stage/<target>/ (see
# packaging/build.sh) and the disk image to install it from:
# dist/packages/SlotPilot-<version>-macos-{apple-silicon,intel}.dmg.
#
# Signed only ad hoc (no certificate), which macOS needs to run programs on
# Apple silicon at all and to tell an intact app from a damaged one. Runs on
# macOS.
set -euo pipefail
cd "$(dirname "$0")/../.."

target=${1:?usage: packaging/macos/build.sh <target>}
case "$target" in
  aarch64-*) machine=apple-silicon ;;
  x86_64-*) machine=intel ;;
  *)
    echo "no macOS app for $target" >&2
    exit 2
    ;;
esac

stage=dist/stage/$target
root=dist/macos-$machine
app=$root/SlotPilot.app
rm -rf "dist/macos-${machine:?}"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/de.lproj" \
  dist/packages

sed "s|@NUMBER@|$(packaging/version.sh number)|" packaging/macos/Info.plist \
  > "$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist"
cp packaging/macos/de.lproj/InfoPlist.strings "$app/Contents/Resources/de.lproj/"
plutil -lint "$app/Contents/Resources/de.lproj/InfoPlist.strings"
install -m755 "$stage/slotpilot-tray" "$stage/slotpilot-server" "$app/Contents/MacOS/"
cp "$stage/LICENSE" "$stage/README.md" "$app/Contents/Resources/"
cp -R "$stage/third-party" "$app/Contents/Resources/third-party"

icons=$root/SlotPilot.iconset
mkdir "$icons"
for size in 16 32 128 256 512; do
  for scale in 1 2; do
    suffix=
    if [ "$scale" = 2 ]; then suffix=@2x; fi
    sips -z $((size * scale)) $((size * scale)) ui/public/icon.png \
      --out "$icons/icon_${size}x$size$suffix.png" > /dev/null
  done
done
iconutil --convert icns --output "$app/Contents/Resources/SlotPilot.icns" "$icons"
rm -rf "${icons:?}"

# From the inside out: the app's signature covers the service's program.
codesign --force --sign - --identifier io.github.element54.slotpilot.server \
  "$app/Contents/MacOS/slotpilot-server"
codesign --force --sign - "$app"
codesign --verify --deep --strict --verbose=2 "$app"

# The window shows the app beside the folder to drag it to.
ln -s /Applications "$root/Applications"
image=dist/packages/SlotPilot-$(packaging/version.sh file)-macos-$machine.dmg
rm -f "$image"
for try in 1 2 3 4 5; do
  # Sometimes "Resource busy" while the system still looks at the files.
  if hdiutil create -volname SlotPilot -srcfolder "$root" -fs HFS+ \
    -format UDZO -ov "$image"; then
    break
  fi
  test "$try" -lt 5
  sleep 5
done
