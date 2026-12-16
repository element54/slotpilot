# Installation overview

Download SlotPilot for your system from the [releases](https://github.com/element54/slotpilot/releases):

| System | File | Guide |
|---|---|---|
| Windows 10 and 11 | `SlotPilot-…-windows-x86_64-setup.exe` | [Windows](../operations/installation/windows.md) |
| macOS 11 and later | `SlotPilot-…-macos-apple-silicon.dmg`, for older Macs `…-macos-intel.dmg` | [macOS](../operations/installation/macos.md) |
| Debian 12, Ubuntu 22.04 and later, with a desktop | `slotpilot_…_amd64.deb` and `slotpilot-desktop_…_amd64.deb` | [Debian and Ubuntu](../operations/installation/linux.md#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) |
| Raspberry Pi OS (64-bit, bookworm and later) | the same two, `…_arm64.deb` | [with](../operations/installation/linux.md#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) or [without](../operations/installation/linux.md#as-a-system-service-without-a-desktop) a desktop |
| Other Linux desktops | `SlotPilot-…-x86_64.AppImage` or `…-aarch64.AppImage` | [AppImage](../operations/installation/linux.md#appimage) |
| Arch Linux | built from the PKGBUILD in the [repository](https://github.com/element54/slotpilot) | [Arch Linux](../operations/installation/linux.md#arch-linux) |
| Any of them, without installing | `slotpilot-v….tar.gz` or `.zip` | [Archives](../operations/installation.md#archives) |

Start **SlotPilot** from the menu. It [sits in the tray](../operations/service-and-tray.md#in-the-desktops-tray) (the menu bar on macOS), runs the service, which opens the start page (race control) in the browser once it has started, as long as the [browser setting](../operations/service-and-tray.md#opening-a-browser-after-the-start) says so (the default); the tray's menu opens it again: http://localhost:8080, or the machine's address from another device on the network. On the first visit the browser shows only a setup page that creates the first administrator.

Nothing starts by itself when you log in unless you switch it on, in the tray's menu or in the Windows installer. The programs are not signed with a paid certificate, so Windows and macOS warn at the first start; the guides say how to open them. `SHA256SUMS` in each release lets you check what you downloaded.
