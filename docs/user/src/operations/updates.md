# Updates

This page shows how to update SlotPilot to a new version, what happens to your data on the way, and how to go back if you need to.

In short: make a backup, install the new version as you installed the old one, and restart SlotPilot between races.

New versions are on the [releases](https://github.com/element54/slotpilot/releases) page. Download the same kind of file you installed from.

## Before you update

1. **Pick a moment between races.** No package ends a race under way, but the new version only starts with the next start of the service.
2. **Make a backup.** On **Admin** → **Tools** → **Backup**, click **Back up now** on the **Automatic backups** tab, or **Download backup** on the **Back up** tab. See [Backup and restore](backup-and-restore.md).

> **Note:** SlotPilot does not back up by itself before an update. Only with this backup can you go back to the old version later.

## Updating

### Windows

Open the installer of the new version. It ends SlotPilot first and keeps the data, the folder and the start at login.

During a run, SlotPilot asks before it ends. If you decline, the installer says that SlotPilot is still running and installs nothing.

### macOS

Choose **Quit** in the tray's menu and replace the app in **Applications** with the new one.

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

## Going back to an older version

Once the new version has started, an older version does not open the data any more. The service does not start and says that the database is newer than it knows. A backup made by a newer version cannot be restored into an older one either.

To go back, use the backup you made [before the update](#before-you-update):

1. Quit SlotPilot, or stop the system service.
2. Move the [data folder](installation.md#where-the-data-is) aside, e.g. rename it.
3. Install the older version and start it. With an empty data folder, it shows the page that creates the [first administrator](users-and-tokens.md#the-first-administrator).
4. Create the first administrator.
5. Restore your backup on the **Restore** tab of **Admin** → **Tools** → **Backup** (see [Restoring a backup](backup-and-restore.md#restoring-a-backup)).
6. Log in with the users of the backup.
