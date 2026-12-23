# Updates

This page shows how to update SlotPilot to a new version and what happens to your data on the way.

In short: make a backup, install the new version as you installed the old one, and restart SlotPilot between races. Before the new version changes the database, it backs up everything by itself.

SlotPilot updates from version 0.1.0 on. An installation of a version before 0.1.0 updates through 0.2.0 first (see [Updating from a version before 0.1.0](#updating-from-a-version-before-010)).

New versions are on the [releases](https://github.com/element54/slotpilot/releases) page. Download the same kind of file you installed from. On macOS you build the new version yourself.

## Checking for a new version

SlotPilot never looks for a new version by itself. Administrators check by hand:

1. Open **Admin** → **System** → **Service**.
2. Click **Check for a new version** beside the **Version**. The computer the service runs on needs internet for this.

If there is a newer version, the page shows:

- **The package** to download, for the computer the service runs on, not for the device you look at the page with. SlotPilot offers the kind it was installed from, for example the Windows installer. If it cannot tell, it lists every kind for that system: choose the one you installed from. With `slotpilot-desktop` on Debian and Ubuntu, you need both packages listed. Where there is no ready-made package (macOS, Arch Linux), only the release page is linked.
- **Release page on GitHub**, with every file of the version.
- **Checksums (SHA256SUMS)**, to [check what you downloaded](installation.md#programs-without-a-signature).
- **Changes in …**: click it to read what changed, in English. If you skipped versions, each one is listed.

Release candidates and other pre-releases are never offered. If you run one, SlotPilot offers its finished version once that is out.

SlotPilot only offers the download. It downloads and installs nothing itself: update as described below. What the check sends is on the page [Network and display address](network.md#what-goes-to-the-internet).

| If the page says | What to do |
|---|---|
| "Cannot reach GitHub." | Check the internet connection of the computer the service runs on. Without one, look at the releases page on another device. |
| "GitHub takes no more requests from this internet connection for now." | GitHub limits the requests per hour from one connection. Try again in an hour, or open the releases page. |
| "GitHub answered something unexpected." | Try again later, or open the releases page. |

## Before you update

1. **Pick a moment between races.** No package ends a race under way, but the new version only starts with the next start of the service.
2. **Make a backup.** On **Admin** → **System** → **Backup**, click **Back up now** on the **Automatic backups** tab, or **Download backup** on the **Back up** tab. See [Backup and restore](backup-and-restore.md).

> **Note:** SlotPilot also backs up by itself when the new version first starts, before it changes the database (see [The backup before an update](#the-backup-before-an-update)). A backup of your own, made before you install, also keeps what an update cannot: for instance if the computer fails on the way.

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

You don't need to do anything for your data. When the new version starts, it takes over what the old one left, from 0.1.0 on:

- **The database** (users, drivers, cars, teams, results, settings) is brought up to the new version at the first start, in one step, after a backup of everything (see [The backup before an update](#the-backup-before-an-update)). If that fails, the database stays as it was.
- **Track and race profiles**, photos, melodies and voices are read as they are.
- **Settings** made in the browser stay. A setting that is new in this version starts with its default.
- **The tray's choices** (log files, start at login) stay.
- **A run that was interrupted** by the restart is offered for recovery, as after any restart.
- **The system service's settings** in `/etc/default/slotpilot` stay. Overrides made with `systemctl edit slotpilot` stay too.

> **Note:** If both you and the new version changed `/etc/default/slotpilot`, `apt` asks which to keep. On Arch Linux the new one is saved beside it as `/etc/default/slotpilot.pacnew`.

## The backup before an update

When the new version starts for the first time and its database needs changes, it first backs up everything, as an automatic backup would: the database as the old version left it, the track and race profiles, photos, melodies and extensions, and the speech voices if the automatic backups hold them (see [Automatic backups](backup-and-restore.md#automatic-backups)). Only then does it change the database.

- **Where**: into the folder of the automatic backups, by default `backups` in the data folder, named `slotpilot-before-update-<time>.zip` (the time in UTC).
- **When**: only if the update changes the database. A new installation and an update that leaves the database as it is make none.
- **How many**: the newest 3 stay; older ones are deleted. This does not depend on **Automatic backups to keep**, and automatic backups never delete them.
- **Restoring**: the list **Backups** on the **Restore** tab shows them with the kind **Before an update**, to download or restore (see [Restoring a backup](backup-and-restore.md#restoring-a-backup)).

### If the backup fails

If the backup cannot be written, for example because the USB stick or network drive set as the folder is not there or the disk is full, the service does not start, and the database stays as it was. The log says why ("cannot back up before the database is brought up to date …"); the tray shows the message too, and the system service writes it to its journal (`journalctl -u slotpilot`).

Fix the cause, for example plug in the stick, and start SlotPilot again. If that is not possible, start it once with the option `--skip-update-backup`: it then changes the database without the backup.

- **With a desktop**: quit the tray and run `slotpilot-server --skip-update-backup` in a terminal. Once the service runs, stop it with **Ctrl** + **C** and start **SlotPilot** as always.
- **The system service**: put `SLOTPILOT_OPTIONS=--skip-update-backup` into `/etc/default/slotpilot` and restart it with `sudo systemctl restart slotpilot`. Take the line out again afterwards.

### Going back with it

An older version cannot open the database of a newer one: it does not start and says the database is "newer than this SlotPilot knows". To go back to the version you had before the update:

1. Copy the newest `slotpilot-before-update-<time>.zip` somewhere safe.
2. Install the older version, and move `slotpilot.db` out of the [data folder](installation.md#where-the-data-is) (keep it, it holds what was entered since the update).
3. Start the older version and create a [first administrator](users-and-tokens.md#the-first-administrator).
4. Restore the copied file on the **Restore** tab with **Choose backup file (ZIP) …** (see [Restoring a backup](backup-and-restore.md#restoring-a-backup)).

Everything entered since the update is then gone from SlotPilot.

## Updating from a version before 0.1.0

SlotPilot takes over the data of 0.1.0 and every later version. What versions before 0.1.0 left (development builds that were never released) is no longer read:

- **The database**: the new version does not start, and the log and the tray say the database is "from a SlotPilot before 0.1.0". Nothing is changed.
- **Backups** made by such a version are refused with "This backup was made by a SlotPilot before 0.1.0." ([`backup_too_old`](../reference/errors.md#backup_too_old)).
- **Drivers files** of such a version are refused on import.
- **A run that was interrupted** under such a version is not offered for recovery.
- **Track profiles** that give an OSRP device a watchdog time (`watchdog_s`) are listed with a problem.

To update such an installation:

1. Install SlotPilot 0.2.0 and start it once. It brings the database up to date, after its [backup before an update](#the-backup-before-an-update).
2. In 0.2.0, open each track profile with an OSRP device and save it again, and export the drivers once more if you keep drivers files from before.
3. Install the new version as described above.

A backup from before 0.1.0 is restored the same way: restore it into 0.2.0 and make a new backup there, which the new version takes.

## Updating from 0.1.0 to 0.2.0

SlotPilot 0.1.0 was the first release, 0.2.0 the next. Updating to it needs nothing from you; this section says what changes and what carries over. What a newer version leaves behind for 0.1.0 is in [Going back to SlotPilot 0.1.0](#going-back-to-slotpilot-010).

### Extension packages

- **Packages and parts**: themes, layouts, certificate designs and plugins come in extension packages. A package may hold several of them; each is a part, known as `<package>/<part>` in links, presets and the API. The **Extensions** page lists the packages on its **Installed** tab and the parts on the **Themes**, **Certificates**, **Layouts** and **Plugins** tabs (see [Themes and extensions](themes-and-extensions.md)).
- **Layouts**: a club can make race views of its own from blocks (see [Own race views](../race-control/own-layouts.md)), offered on **Set up a display** under **Own layouts**. The race views that come with SlotPilot look as before. The TV big screen, the timing tower, the driver cockpit, the driver cockpit in columns, the sports gauges, the chronograph and the vintage board are now made of blocks, which you can copy as layouts.
- **Plugins** bring race views and blocks (see [Plugins](plugins.md)). SlotPilot comes with none. The plugins of a package run only after an administrator approves them, once for the whole package (see [Approving a package's plugins](plugins.md#approving-a-packages-plugins)). Their code runs in the browsers of the displays with the login of whoever looks at them: install only plugins you trust.
- **What plugins can do**: in this version they only show. Connections to other programs, commands and race formats of their own come later (see [What a plugin is](plugins.md#what-a-plugin-is)).
- **Plugin versions**: a plugin is made for one version of SlotPilot's interface for plugins (`"api": 1`) and loads only on a SlotPilot of that version. Updates that only add to the interface keep the version. An update that raises it says so here; a plugin made for the old version is then listed with its problem until its author brings out a new one (see [Versions](../reference/writing-plugins.md#versions)).
- **The pages** of SlotPilot let in scripts, images, fonts and connections only from SlotPilot itself, which keeps a plugin from loading anything from the internet. Race views can still be shown in a frame of another page (see [Other programs and web pages](network.md#other-programs-and-web-pages)).
- **Backups** hold the packages, which parts are switched off, and the plugins' settings and approval (see [What a backup holds](backup-and-restore.md#what-a-backup-holds)).
- **Packages of development builds**: a package made for a development build before 0.2.0 in the older format, with one part and its kind, is refused. Make it again with the current [manifest](../reference/theme-format.md#the-manifest).

### Buttons at the track

The track profile's **Buttons** tab lists every button and switch at the track in one table: the lanes' chaos buttons, the chaos buttons of no lane (once on the **Chaos** tab) and the new start buttons (see [Buttons](../race-control/track-profiles.md#buttons)).

- **Track profiles** of 0.1.0 are read as they are: their chaos buttons appear in the table, the lanes' first.
- **Saving** a track profile writes it in the new form, which 0.1.0 cannot read (see [Going back to SlotPilot 0.1.0](#going-back-to-slotpilot-010)). Profiles you have not saved since the update stay in the old form.

### Links and presets from older versions

A race view's link now names its colour scheme with `mode=light` or `mode=dark` and may name a theme with `theme=<id>`. The race views have new names in their links too: `/view/slotpilot-tv` instead of `/view/tv`, and so on for every design (`slotpilot-tower`, `slotpilot-phone`, `slotpilot-chaos` …).

- **Links, QR codes and bookmarks** with the old names (`/view/tv`) still open their design, with all their settings; the address bar then shows the new name. You don't need to print QR codes again for this.
- **New links and QR codes** use the new names.
- **Links and QR codes** made by 0.1.0, with `theme=light` or `theme=dark`, lose their colour scheme: the display shows the theme set for all displays in the device's colour scheme. Make them again on **Set up a display** (printed QR codes too) to get the colour scheme back.
- **Presets** keep their design and their colour scheme: SlotPilot reads the old form as it is, and saving a preset again writes the new one, with the new name. Nothing is changed in the database.
- **One logo**: the race views show one logo instead of the SlotPilot logo or the theme's beside the track's: the track profile's, else the theme's, else the SlotPilot logo (see [The designs](../race-control/race-views.md#the-designs)). The timing tower, the vintage board and the phone show it too.
- **Show logo**: the switch **Track logo** is now **Show logo** and hides the one logo. Links with `track_logo=off` and presets that hid the track logo now hide it, and layouts keep the settings of their blocks **Logo** and **Head**.

### The menu

- **Set up a display** is in the section **Public**, below **Race**.
- **Pages are grouped by task.** In **Public**, **Results**, **Records**, **Statistics** and **Event log** are in the group **Evaluation**, **Series** and **Race evenings** in **Competitions**. **Admin** has only groups: **Track & devices**, **Access**, **Appearance & output** and **System**. The groups **Settings** and **Tools** are gone, and the settings page **Results** is now **Results & printing**. The admin groups start folded; which sections were open stays as it was.
- **Displays** lists only the presets marked **Show in menu** on the **Presets** tab of **Set up a display** (see [The Presets tab](../race-control/race-views.md#the-presets-tab)). The designs and your layouts are no longer listed there; choose them on **Set up a display**. Presets saved before the update are not marked, so the section is hidden until race control marks one.

### Printouts and certificates

- **Always light.** Printed results, race evenings, series and the guests' sign-up notice print light on white paper, also from dark mode, and never in a theme.
- **A logo at the top.** They show the [logo for printouts](../race-control/results-and-analysis.md#logo-for-printouts) at the top, else the track logo, else the logo of the theme set for the displays, else the SlotPilot logo. Certificates show it too, and those of race evenings and series now have a logo as well. The designs that come with SlotPilot no longer have a small SlotPilot logo of their own; their logo place shows this logo.
- **The design chosen for certificates** stays: the five designs that come with SlotPilot keep their names, so the design race control chose last is offered first again. Designs of your own are new ([Certificate designs](certificate-designs.md)).
- **Backups** hold the logo for printouts and your certificate designs.

### Names of runs

Race control can name a run in setup before it starts it, or later on its result (see [Naming a run](../race-control/practice-qualifying-race.md#naming-a-run)). The name belongs to the setup: every browser of race control shows it, and a start from the buttons over a race view uses it too. Runs saved before the update have no name and show as before. Backups hold the names.

### Browser settings

**Admin** → **System** → **Browser settings** now ticks what opens after the service starts: the start page and any number of presets (see [Opening a browser after the start](service-and-tray.md#opening-a-browser-after-the-start)). The earlier choice stays: **Nothing** has no box ticked, **Start page** the start page, and a preset that preset.

### Programs that use the API

Programs that talk to SlotPilot's [API](../reference/api.md), such as a stream overlay, may need changes:

- **Errors** come as problems (`application/problem+json`). The code is the part of `type` after `#`. Programs that read `error` from an error answer need updating. See [Errors](../reference/errors.md#problems).
- **Track profiles** list their buttons in `buttons`, each with its device, input, kind, what it does and, for a chaos button, its lane, instead of the lanes' `chaos_button` and the profile's `chaos_buttons`. The API serves every track profile this way, the ones saved by 0.1.0 too. A profile sent with both is refused.
- **Links** to race views name the colour scheme with `mode=`, no longer with `theme=` (see above), and the design by its new name, `/view/slotpilot-tv` (the old names still work).
- **Presets** have `in_menu`, whether the menu lists them; a program that changes a preset and leaves it out keeps it as it is. The status has `presets_revision`, which changes with every preset made, changed or deleted.
- **Presets** name their design in `design` by the new name, such as `slotpilot-tv`; presets saved before the update still have the old one (`tv`) until they are saved again. Read both.
- **Extensions**: themes, layouts, certificate designs and plugins are named `<package>/<part>`.
- **Names of runs**: results, the run under way and replays have `name` (`null` without one). A CSV export of a named run begins with a title row of the name, and its file name carries the name too. The command `name_next_run` names the next run, which the snapshot shows as `next_run_name`; a start without a name of its own names its run with it.

## Going back to SlotPilot 0.1.0

0.1.0 cannot open the database of a newer version: go back with the backup made before the update, as [Going back with it](#going-back-with-it) describes. After that:

- **Track profiles** saved by the new version have their buttons in a form 0.1.0 cannot read, so it cannot use them. Those not saved since the update work as before, and the backup made before the update holds every profile as it was.
- **Extensions**: 0.1.0 knows no themes, layouts, certificate designs or plugins and ignores them. The folder `extensions` stays in the data folder unused, and every page shows 0.1.0's look. The packages are there again when you update once more.
- **Links, QR codes and presets** made by the new version open without their colour scheme (in the device's) and without their theme. A link or QR code with a new name, to a layout or to a plugin's race view opens **Set up a display** instead, and a preset saved by the new version opens as the TV big screen. Links and presets made before the update work as before.
- **Printouts** print as 0.1.0 did: without the logo for printouts, whose file stays in the data folder unused, and race evenings and series from dark mode in dark.
- **Certificates**: if a design of your own was chosen, 0.1.0 offers **Classic** instead. It keeps the choice, so after you update once more your own design is offered first again.

### Backups and older versions

- **A backup made by 0.1.0** holds no extension packages and no logo for printouts. Restoring it into a newer version removes those there are.
- **A newer backup restored into 0.1.0**: 0.1.0 refuses a backup that holds extension packages, with "This file is not a usable SlotPilot backup." ([`invalid_backup`](../reference/errors.md#invalid_backup)). Restore the backup made before the update instead. A backup with the logo for printouts but no packages can be restored; 0.1.0 leaves the logo alone.
- **Presets in a newer backup** restored into 0.1.0 open as the TV big screen if they were saved since the update.

> **Note:** To keep the data entered since the update, export your extension packages on the **Installed** tab, delete them and make a new backup. 0.1.0 can restore that one.
