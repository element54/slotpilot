# Installation per system

This page covers what every installation has in common: the two programs, the archives that need no installation, programs without a signature, where your data is, and uninstalling. What to download for each system is in the [installation overview](../getting-started/installation.md).

The steps for each system are on its own page:

- [Linux](installation/linux.md): Debian, Ubuntu, AppImage, Arch Linux, and the system service without a desktop
- [Windows](installation/windows.md)
- [macOS](installation/macos.md)
- [Raspberry Pi](installation/raspberry-pi.md)

## The two programs

Every package holds two programs:

- **The service** `slotpilot-server` does the work and serves every page in the browser.
- **The tray** `slotpilot-tray` starts and stops the service on a desktop.

On a desktop you start **SlotPilot** from the menu, which starts the tray. On a computer without a desktop, the service runs by itself as a [system service](installation/linux.md#as-a-system-service-without-a-desktop). [Service and tray](service-and-tray.md) explains both.

## Archives

The archives (`slotpilot-v….tar.gz` for Linux, `.zip` for Windows) hold both programs and need no installation:

1. Unpack the archive into a folder where it can stay.
2. Start `slotpilot-tray` for the tray, or `slotpilot-server` in a console for the service alone.
3. Open `http://localhost:8080` in a browser, if it does not open by itself.

The browser pages and the handbook are built into the service.

## Programs without a signature

The programs are not signed with a paid certificate. That is why Windows warns at the first start; the page for [Windows](installation/windows.md) says how to open them anyway. On macOS you build SlotPilot yourself; the page for [macOS](installation/macos.md) says what to do if macOS warns all the same.

Each release has a file `SHA256SUMS` with the checksums of its files, so you can check what you downloaded.

## Where the data is

SlotPilot keeps everything in one data folder:

- the database (users, drivers, cars, results, settings);
- the track and race profiles;
- photos, melodies and voices;
- the logo for printouts and the slide show's own images;
- the [extension packages](themes-and-extensions.md) you uploaded or made here (themes, layouts, certificate designs, plugins), in `extensions`;
- the [automatic backups](backup-and-restore.md) and the copies made before updates and restores, in `backups`;
- the tray's log files, in `logs`.

To open it, use **Open data folder** in the tray's menu. The **Service** page in the browser shows it under **Data folder**.

| Installation | Data folder |
|---|---|
| Windows | `%APPDATA%\SlotPilot` |
| macOS | `~/Library/Application Support/SlotPilot` |
| Linux, on the desktop | `~/.config/slotpilot` |
| Linux, the system service | `/var/lib/slotpilot` |

The environment variable `SLOTPILOT_DATA_DIR` sets another folder. Set it before you start the tray or the service; the tray hands it on to the service.

> **Note:** To move SlotPilot to another computer, or from the desktop to the system service, make a backup on **Admin** → **System** → **Backup** and restore it there. Do not copy the folder by hand. See [Moving to another computer](backup-and-restore.md#moving-to-another-computer).

## Uninstalling

Uninstalling keeps the data, so you can install SlotPilot again later and carry on. If you want the data gone, delete the [data folder](#where-the-data-is) yourself afterwards. Only on Windows you are asked whether to delete the data too; the default is to keep it.

| Installation | How to uninstall |
|---|---|
| **Windows** | Settings → Apps → Installed apps → SlotPilot → Uninstall. This also switches off the start at login. |
| **macOS** | Switch off **Start at login** in the tray's menu, quit SlotPilot and move the app to the trash. Delete the folder with the source too, if you like. |
| **Debian, Ubuntu, Raspberry Pi OS** | Quit SlotPilot, then run `sudo apt remove slotpilot-desktop slotpilot`. This also stops and switches off the system service. Not even `apt purge` deletes the data: it tells you where the data of the system service is and how to delete it. |
| **Arch Linux** | `sudo pacman -Rns slotpilot-desktop slotpilot`. The data of the system service stays in `/var/lib/slotpilot`. |
| **AppImage** | Switch off **Start at login** in the tray's menu, quit SlotPilot and delete the file. |
| **Archives** | Switch off **Start at login** in the tray's menu if you switched it on, quit SlotPilot and delete the folder. |

> **Note:** Leftovers of the start at login:
>
> - **macOS**: if you forgot to switch off the start at login, delete `~/Library/LaunchAgents/io.github.element54.slotpilot.plist`.
> - **Linux**: a leftover entry for the start at login does nothing once the program is gone. It is `~/.config/autostart/slotpilot-tray.desktop`, if you want to delete it.
