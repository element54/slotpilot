#!/usr/bin/env bash
# Puts the files every Linux package has in common below a folder:
#
#   packaging/linux/install.sh service <stage> <root>   the service, its
#                          unit, settings and udev rule, the notices
#   packaging/linux/install.sh desktop <stage> <root>   the tray, its menu
#                          entry and icons
#
# <stage> is dist/stage/<target> (see build.sh). Needs rsvg-convert.
set -euo pipefail

what=${1:?} stage=${2:?} root=${3:?}
here=$(cd "$(dirname "$0")" && pwd)

case "$what" in
  service)
    install -Dm755 "$stage/slotpilot-server" "$root/usr/bin/slotpilot-server"
    install -Dm644 "$here/slotpilot.service" "$root/usr/lib/systemd/system/slotpilot.service"
    install -Dm644 "$here/slotpilot.default" "$root/etc/default/slotpilot"
    install -Dm644 "$here/70-slotpilot.rules" "$root/usr/lib/udev/rules.d/70-slotpilot.rules"
    install -Dm644 -t "$root/usr/share/doc/slotpilot" "$stage/README.md"
    install -Dm644 -t "$root/usr/share/doc/slotpilot/third-party" "$stage"/third-party/*
    ;;
  desktop)
    install -Dm755 "$stage/slotpilot-tray" "$root/usr/bin/slotpilot-tray"
    install -Dm644 -t "$root/usr/share/applications" "$here/slotpilot-tray.desktop"
    icons=$root/usr/share/icons/hicolor
    install -Dm644 "$here/../../ui/public/icon.svg" "$icons/scalable/apps/slotpilot.svg"
    for size in 48 128 256; do
      mkdir -p "$icons/${size}x$size/apps"
      rsvg-convert -w "$size" -h "$size" "$here/../../ui/public/icon.svg" \
        -o "$icons/${size}x$size/apps/slotpilot.png"
      chmod 644 "$icons/${size}x$size/apps/slotpilot.png"
    done
    ;;
  *)
    echo "usage: $0 service|desktop <stage> <root>" >&2
    exit 2
    ;;
esac
