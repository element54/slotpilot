# Installation per system

The [installation overview](../getting-started/installation.md) lists what to download for each system. How to install it: [Linux](installation/linux.md), [Windows](installation/windows.md), [macOS](installation/macos.md), [Raspberry Pi](installation/raspberry-pi.md).

## Archives

The archives hold both programs and need no installation: unpack one and start `slotpilot-tray` for the tray or `slotpilot-server` for the service in a console. The browser UI is built into the service. On macOS, remove the mark of the download first: `xattr -dr com.apple.quarantine <folder>`.

## Where the data is

Drivers, cars, profiles, results and settings are in one folder, with the log files of the tray in `logs` in it ("Open data folder" in the tray's menu). `SLOTPILOT_DATA_DIR` sets another one.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\SlotPilot` |
| macOS | `~/Library/Application Support/SlotPilot` |
| Linux | `~/.config/slotpilot` |
| The system service | `/var/lib/slotpilot` |

To move it to another computer or from the desktop to the system service, use the backup page (admin section) instead of copying the folder.

## Uninstalling

Uninstalling keeps the data; only on Windows you are asked whether to delete it too. To delete it elsewhere, delete the [folder](#where-the-data-is) afterwards.

- **Windows**: Settings → Apps → Installed apps → SlotPilot → Uninstall. This also switches off the start at login.
- **macOS**: switch off the start at login in the menu, quit SlotPilot and move the app to the trash. If you forgot the first, delete `~/Library/LaunchAgents/io.github.element54.slotpilot.plist`.
- **Debian, Ubuntu, Raspberry Pi OS**: quit SlotPilot, then `sudo apt remove slotpilot-desktop slotpilot`. Not even `apt purge` deletes the data; it says where the data of the system service is and how to delete it.
- **Arch Linux**: `sudo pacman -Rns slotpilot-desktop slotpilot`.
- **AppImage**: switch off the start at login in the menu, quit SlotPilot and delete the file.

On Linux an entry for the start at login that is left over does nothing; it is `~/.config/autostart/slotpilot-tray.desktop`.
