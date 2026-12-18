# Updates

This page shows how to update SlotPilot to a new version and what happens to your data on the way.

In short: make a backup, install the new version as you installed the old one, and restart SlotPilot between races.

New versions are on the [releases](https://github.com/element54/slotpilot/releases) page. Download the same kind of file you installed from. On macOS you build the new version yourself.

## Before you update

1. **Pick a moment between races.** No package ends a race under way, but the new version only starts with the next start of the service.
2. **Make a backup.** On **Admin** → **Tools** → **Backup**, click **Back up now** on the **Automatic backups** tab, or **Download backup** on the **Back up** tab. See [Backup and restore](backup-and-restore.md).

> **Note:** SlotPilot does not back up by itself before an update. Make one, so your data is safe if something goes wrong on the way.

## Updating

### Windows

Open the installer of the new version. It ends SlotPilot first and keeps the data, the folder and the start at login.

During a run, SlotPilot asks before it ends. If you decline, the installer says that SlotPilot is still running and installs nothing.

### macOS

Build the new version and replace the app in **Applications** with it, as the page [macOS](installation/macos.md#updating) shows.

> **Note:** Since the app is not signed with a certificate, macOS may take the new version for another app and ask for the access to the local network and Bluetooth again.

### Debian, Ubuntu and Raspberry Pi OS

Install the new packages with the same command as the first time:

```sh
sudo apt install ./slotpilot_*.deb ./slotpilot-desktop_*.deb    # with a desktop
sudo apt install ./slotpilot_*.deb                              # the system service alone
```

SlotPilot goes on running as it is; nothing is restarted, since a race may be on. The new version starts with the next start:

- **With a desktop**: choose **Quit** in the tray's menu, then start **SlotPilot** again from the menu.
- **The system service**: restart it when it suits you, with **Restart** on the **Service** page or with `sudo systemctl restart slotpilot`.

The package also keeps `needrestart` from restarting the system service after updates of other packages.

### AppImage

Quit SlotPilot and replace the old file with the new one.

If **Start at login** is on, delete the old file before you open the new one: the new one then takes over the start at login.

### Arch Linux

Fetch the new version in your clone and build the packages again:

```sh
cd slotpilot
git fetch --tags
git checkout v<version>        # the release you want
cd packaging/arch
makepkg -si
```

As on Debian, the running system service is not restarted; restart it when it suits you. With the tray, quit SlotPilot and start it again.

### Archives

Quit SlotPilot, unpack the new archive and start the programs from the new folder. The data is not in the folder, so it stays.

If **Start at login** is on, delete the old folder before you start the new one: the new one then takes over the start at login.

## What carries over

You don't need to do anything for your data. When the new version starts, it takes over what the old one left:

- **The database** (users, drivers, cars, teams, results, settings) is brought up to the new version at the first start, in one step. If that fails, the database stays as it was.
- **Track and race profiles**, photos, melodies and voices are read as they are.
- **Settings** made in the browser stay. A setting that is new in this version starts with its default.
- **The tray's choices** (log files, start at login) stay.
- **A run that was interrupted** by the restart is offered for recovery, as after any restart.
- **The system service's settings** in `/etc/default/slotpilot` stay. Overrides made with `systemctl edit slotpilot` stay too.

> **Note:** If both you and the new version changed `/etc/default/slotpilot`, `apt` asks which to keep. On Arch Linux the new one is saved beside it as `/etc/default/slotpilot.pacnew`.

## Links and presets from older versions

SlotPilot 0.1.0 and earlier have no themes. In later versions, a race view's link names its colour scheme with `mode=light` or `mode=dark` and may name a theme of its own with `theme=<id>`.

- **Links and QR codes** made by 0.1.0 or earlier, with `theme=light` or `theme=dark`, lose their colour scheme: the display shows the theme set for all displays in the device's colour scheme. Make them again on **Set up a display** (printed QR codes too) to get the colour scheme back.
- **Presets** keep their colour scheme: SlotPilot reads the old form as it is, and saving a preset again writes the new one. Nothing is changed in the database.
- **Going back** to 0.1.0 or earlier: links, QR codes and presets made by the new version open there without their colour scheme (in the device's) and without their theme.

## Themes and backups

Since themes came, after SlotPilot 0.1.0, a backup holds the `extensions` folder of the data folder with your own themes (see [What a backup holds](backup-and-restore.md#what-a-backup-holds)).

- **A backup made by SlotPilot 0.1.0 or earlier** holds no extensions: restoring it removes the extensions there are.
- **Going back** to 0.1.0 or earlier: that version does not know themes and ignores them. The folder `extensions` stays in the data folder unused, and every page shows that version's look; the themes are there again when you update once more.
- **Restoring there**: if you have themes of your own or other packages, that version cannot restore a newer backup. It refuses it with "This file is not a usable SlotPilot backup." ([`invalid_backup`](../reference/errors.md#invalid_backup)). Restore the backup you made before the update instead.

> **Tip:** To keep the data entered since the update, first export your themes and other packages, delete them on the **Extensions** page and make a new backup. That version can restore this one.

## Programs that use the API

Programs that talk to SlotPilot's [API](../reference/api.md), such as a stream overlay, may need changes after SlotPilot 0.1.0:

- **Errors** come as problems (`application/problem+json`). The code is the part of `type` after `#`. Programs that read `error` from an error answer need updating. See [Errors](../reference/errors.md#problems).
- **Links** to race views name the colour scheme with `mode=`, no longer with `theme=` (see above).
