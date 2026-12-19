# Installation overview

Download SlotPilot for your system, install it with the guide for that system, and open it in the browser. On macOS you build it yourself. The first visit creates the first administrator.

## Download

Download SlotPilot for your system from the [releases](https://github.com/element54/slotpilot/releases):

| System | File | Guide |
|---|---|---|
| Windows 10 and 11 | `SlotPilot-…-windows-x86_64-setup.exe` | [Windows](../operations/installation/windows.md) |
| macOS 11 and later | none: you build it yourself | [macOS](../operations/installation/macos.md) |
| Debian 12, Ubuntu 22.04 and later, with a desktop | `slotpilot_…_amd64.deb` and `slotpilot-desktop_…_amd64.deb` | [Debian and Ubuntu](../operations/installation/linux.md#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) |
| Raspberry Pi OS (64-bit, bookworm and later) | the same two, `…_arm64.deb` | [with](../operations/installation/linux.md#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) or [without](../operations/installation/linux.md#as-a-system-service-without-a-desktop) a desktop |
| Other Linux desktops | `SlotPilot-…-x86_64.AppImage` or `…-aarch64.AppImage` | [AppImage](../operations/installation/linux.md#appimage) |
| Arch Linux | built from the PKGBUILD in the [repository](https://github.com/element54/slotpilot) | [Arch Linux](../operations/installation/linux.md#arch-linux) |
| Windows and Linux, without installing | `slotpilot-v….tar.gz` or `.zip` | [Archives](../operations/installation.md#archives) |

`SHA256SUMS` in each release lets you check what you downloaded.

> **Note:** The programs are not signed with a paid certificate, so Windows warns at the first start; its guide says how to open them.

## First start

1. Start **SlotPilot** from your system's start menu or app list. It [sits in the tray](../operations/service-and-tray.md#in-the-desktops-tray) (the menu bar on macOS) and runs the service.
2. Once the service has started, it opens the start page (race control) in the browser, as long as **Admin** → **System** → **Browser settings** says so (the default; see [Opening a browser after the start](../operations/service-and-tray.md#opening-a-browser-after-the-start)). The tray's menu opens it again: http://localhost:8080, or the machine's address from another device on the network.
3. On the first visit the browser shows only a setup page that creates the first administrator.

Nothing starts by itself when you log in to the computer unless you switch it on, in the tray's menu or in the Windows installer.

Next: [Your first race with the simulator](first-race.md), a race in a few minutes without a track.
