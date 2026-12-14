#!/usr/bin/env bash
# Builds the Windows installer from dist/stage/x86_64-pc-windows-msvc/ (see
# packaging/build.sh): dist/packages/SlotPilot-<version>-windows-x86_64-setup.exe.
#
# Installs Inno Setup, of a fixed version, into dist/tools/ for it. Runs in
# Git Bash on Windows; elsewhere with Wine (set WINEPREFIX to a scratch
# folder), which is good enough to try the script.
set -euo pipefail
cd "$(dirname "$0")/../.."

target=x86_64-pc-windows-msvc
inno=6.7.4
setup=$(packaging/fetch.sh "innosetup-$inno.exe" \
  a549929319f9120716677c685535ca4671e4b937b5fdc87e2585f32d8eb30e8c \
  "https://github.com/jrsoftware/issrc/releases/download/is-${inno//./_}/innosetup-$inno.exe")

if command -v cygpath > /dev/null; then
  native() { cygpath -w "$1"; }
  # Else Git Bash takes /OPTION for a path.
  run() { MSYS2_ARG_CONV_EXCL='*' "$@"; }
else
  native() { winepath -w "$1"; }
  # Without winemenubuilder, which writes menu entries and file types into
  # your own home folder, whatever WINEPREFIX says.
  run() { WINEDEBUG=-all WINEDLLOVERRIDES=winemenubuilder.exe=d wine "$@"; }
fi

compiler=$PWD/dist/tools/innosetup-$inno
if ! [ -f "$compiler/ISCC.exe" ]; then
  mkdir -p "$compiler"
  run "$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER /NOICONS \
    "/DIR=$(native "$compiler")"
fi

# The icon the tray's build script made for its program.
icon=$(jq -r 'select(.reason == "build-script-executed"
                     and (.package_id | test("/slotpilot-tray#"))) | .out_dir' \
  "dist/build-$target.json" | tr -d '\r' | tail -n 1)
if command -v cygpath > /dev/null; then icon=$(cygpath -u "$icon"); fi
mkdir -p dist/packages dist/windows
cp "$icon/slotpilot.ico" dist/windows/slotpilot.ico

run "$compiler/ISCC.exe" /Qp \
  "/DVersion=$(packaging/version.sh file)" \
  "/DNumber=$(packaging/version.sh number)" \
  "/DStage=$(native "$PWD/dist/stage/$target")" \
  "/DIcon=$(native "$PWD/dist/windows/slotpilot.ico")" \
  "/O$(native "$PWD/dist/packages")" \
  "$(native "$PWD/packaging/windows/slotpilot.iss")"
