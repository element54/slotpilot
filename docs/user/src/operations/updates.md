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

> **Warning:** An older version of SlotPilot cannot open the database of a newer one: it does not start and says the database is "newer than this SlotPilot knows". To use an older version again, you need the backup SlotPilot made by itself before the update (see [The backup before an update](#the-backup-before-an-update)).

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

SlotPilot 0.1.0 was the first release, 0.2.0 the next. Updating to it needs nothing from you; this section says what changes and what carries over.

### Extension packages

- **Packages and parts**: themes, layouts, certificate designs and plugins come in extension packages. A package may hold several of them; each is a part, known as `<package>/<part>` in links, presets and the API. The **Extensions** page lists the packages on its **Installed** tab and the parts on the **Themes**, **Certificates**, **Layouts** and **Plugins** tabs (see [Themes and extensions](themes-and-extensions.md)).
- **Layouts**: a club can make race views of its own from blocks (see [Own race views](../race-control/own-layouts.md)), offered on **Set up a display** under **Own layouts**. The race views that come with SlotPilot look as before. The TV big screen, the timing tower, the driver cockpit, the driver cockpit in columns, the sports gauges, the chronograph and the vintage board are now made of blocks, which you can copy as layouts.
- **Plugins** bring race views and blocks (see [Plugins](plugins.md)). SlotPilot comes with none. The plugins of a package run only after an administrator approves them, once for the whole package (see [Approving a package's plugins](plugins.md#approving-a-packages-plugins)). Their code runs in the browsers of the displays with the login of whoever looks at them: install only plugins you trust.
- **What plugins can do**: in this version they only show. Connections to other programs, commands and race formats of their own come later (see [What a plugin is](plugins.md#what-a-plugin-is)).
- **Plugin versions**: a plugin is made for one version of SlotPilot's interface for plugins (`"api": 1`) and loads only on a SlotPilot of that version. Updates that only add to the interface keep the version. An update that raises it says so here; a plugin made for the old version is then listed with its problem until its author brings out a new one (see [Versions](../reference/writing-plugins.md#versions)).
- **The pages** of SlotPilot let in scripts, images, fonts and connections only from SlotPilot itself, which keeps a plugin from loading anything from the internet. Race views can still be shown in a frame of another page (see [Other programs and web pages](network.md#other-programs-and-web-pages)).
- **Backups** hold the packages, which parts are switched off, and the plugins' settings and approval (see [What a backup holds](backup-and-restore.md#what-a-backup-holds)).
- **Packages of development builds**: a package made for a development build before 0.2.0 in the older format, with one part and its kind, is refused. Make it again with the current [manifest](../reference/theme-format.md#the-manifest).

### Backups made by 0.1.0

A backup made by 0.1.0 holds no extension packages and no logo for printouts. Restoring it into a newer version removes those there are.

### Buttons at the track

The track profile's **Buttons** tab lists every button and switch at the track in one table: the lanes' chaos buttons, the chaos buttons of no lane (once on the **Chaos** tab) and the new start buttons (see [Buttons](../race-control/track-profiles.md#buttons)).

- **Track profiles** of 0.1.0 are read as they are: their chaos buttons appear in the table, the lanes' first.
- **Saving** a track profile writes it in the new form. Profiles you have not saved since the update stay in the old form.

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

## Updating from 0.2.0 to 0.3.0

Updating to 0.3.0 needs nothing from you either; this section says what changes and what carries over. From 0.1.0 you can update to 0.3.0 directly: the section before this one then holds for you too.

### The menu

- **Lap log** is new under **Race control**: every lap driven on the track (see [Lap log](../race-control/lap-log.md)). It takes over the laps of the results you have.
- **Data import** is new under **Admin** → **System**: results, laps, drivers and more from another race program (see [Data import](data-import.md)).
- **Statistics** has the new tab **Activity**: how much went on at the track (see [Activity](../race-control/records-statistics-certificates.md#activity)).

### Names of the Cockpit-XP devices

The devices called "Legacy Arduino Due" and "Legacy USB-Box" are now **Cockpit-XP Arduino Due** and **Cockpit-XP USB-Box**, in SlotPilot, its logs and this handbook (see [Cockpit-XP controllers](hardware/cockpit-xp.md)). They work as before.

- **Track profiles** with such a device keep working as they are. A profile gets the new name in its file when you save it.
- **Log settings**: if you start the service with `--log-level` or `RUST_LOG` and name `slotpilot_cc_legacy` there, write `slotpilot_cc_cockpitxp` instead.

### Drivers files

Exported drivers files hold birth dates and who is a guest, and have version 4. Files of version 3, exported by 0.1.0 and 0.2.0, are still read (see [Export and import](../race-control/drivers-cars-teams.md#export-and-import)).

### Old log files

[Log files](logs.md#log-files) written by 0.1.0 and 0.2.0 may hold a Wi-Fi password: one that you sent to an OSRP device which did not answer. New ones never do. Look through old log files before you pass them on, or delete them.

### Data of development builds

What versions before 0.1.0 left is no longer read. See [Updating from a version before 0.1.0](#updating-from-a-version-before-010).

### Programs that use the API

Programs that talk to SlotPilot's [API](../reference/api.md) may need changes:

- **Records and ghost laps**: `lap`, the number of the lap, may be `null`, as of a best lap that an imported result only names.
- **Cockpit-XP devices** are named `cockpitxp_arduino_due` and `cockpitxp_usb_box` instead of `legacy_arduino_due` and `legacy_usb_box`. Requests may still use the old names; the answers have the new ones.
- **Drivers files** have version 4; version 3 is still taken.
- **Importing a result into a series** is refused with [`ambiguous_driver`](../reference/errors.md#ambiguous_driver) when a name may be several drivers and the request does not say which.
- **Race evenings**: the `key` of a team put together for a race is made of its drivers' ids instead of its name.

## Updating from 0.3.0 to 0.4.0

You can update directly from 0.1.0 and 0.2.0 too; the sections before this one then hold for you as well.

### What to know first

Your data comes along by itself: results, records, tables, race series, race evenings and profiles. A race evening that is open goes on where it was. A run begun before the update goes on by the old rules, and saved results stay as they are.

After the update:

1. **Enter the regular drivers and the plan** of each series that still runs, with **Change series**. Both are new and empty (see [Series and race days](#series-and-race-days)).
2. **Reload the displays** that were open during the update.
3. **Listen to the announcements** once, above all on a slow computer (see [Speech output](#speech-output)).
4. If you have **programs of your own** that talk to SlotPilot, read [what changes for them](#programs-that-use-the-api-2).

If another club still has 0.3.0 or older, it cannot import your track and race profiles any more: each now has an ID of its own that those versions do not know. Nor can it import the results you export from now on, also those saved before the update: they now name their track with that ID, new ones its lanes too. The other club needs 0.4.0 for that. What it exports, you can import as before.

### Series and race days

The pages **Series** and **Race evenings** are now one: **Public** → **Competitions** → **Series & race days**, with the tabs **Dates**, **Series** and **Plans**. Old links and bookmarks lead there. A race evening is now called a **race day**, its template a **plan**. See [Series and race days](../race-control/series-and-race-days.md).

- **A series is planned as a whole**: its regular drivers, its plan and all its dates at once. Every race day begins with these drivers; you only untick who is missing.
- **Every round of a series is now a race day**, called "Day 1", "Day 2" and so on, or by a name of its own. Where a round and its race evening had different names, the race day has the round's. A finished race evening whose race you assigned to a round afterwards becomes the race day of that round, too, unless its results count in several rounds. If you delete such a race day, it leaves the table of the series too; its results stay saved.
- **Its race counts by itself.** You no longer choose the series in setup: the final race of a race day goes to the series of that day. Assign a single race on its result page (see [Assigning a single race](../race-control/series-and-race-days.md#assigning-a-single-race)). A race evening open during the update keeps the series that was chosen, unless its final race was already driven. A series chosen for a single race is not kept: assign that race once it is driven.
- **One button leads through the day**: after each section it names the next step, e.g. **Next: Qualifying**, and after the last one **Finish race day** closes the day. A race evening still open at the update with every section driven closes by itself.
- **A series at several tracks** is new: one file, the series package, takes a series with its race days, results, drivers and cars from club to club. Every track that takes part needs 0.4.0. See [A series at several tracks](../race-control/series-at-several-tracks.md).
- **Beginning without planning**: **Drive without a date** replaces **Begin race evening** on the **Race** page.

### One list of drivers

SlotPilot now keeps one list of drivers for every kind of run (see [Choosing the drivers](../race-control/practice-qualifying-race.md#choosing-the-drivers)). Before, a race in heats had its own drivers beside those on the lanes. The update takes over the list that belongs to what you had chosen last: with a race in heats its drivers, otherwise the drivers on the lanes. The other list is dropped.

- **A driver is on one lane only.** If a driver was on two, they keep the first.
- **More drivers than lanes**: a race without heats and a mini race then do not start, so that nobody is left out by mistake. In practice and in a qualifying everyone gets their turn, see below.

### Practice and qualifying with more drivers than lanes

- **Practice**: drivers without a lane wait in the list, and you put them on a lane whenever you like, while the practice runs (see [Taking turns in practice](../race-control/practice-qualifying-race.md#taking-turns-in-practice)). Before, that took a practice of its own for each driver. A practice in which nobody changes runs and is saved as before.
- **Qualifying** takes everyone in the list, in groups or one after another (see [Qualifying](../race-control/practice-qualifying-race.md#qualifying)). Your race profiles stay as they are; their format **Everyone at once** is now called **In groups, everyone once**, and **One at a time** is **One at a time on the same lane**. As long as every driver has a lane, both run as before. New is the format **In groups, everyone on every lane**.

### Metre laps

- **Laps read "123,47"** instead of "123 + 47", with a comma in every language: 123 laps and 47 marks. Results you already have show it too. If you enter in the track profile how many [marks per lap](../race-control/track-profiles.md#general) the track has, the marks are filled up with zeros: "123,047".
- **In a race in heats, only a driver's last heat ends with the metre lap** (see [The metre lap in heats](../race-control/heats.md#the-metre-lap-in-heats)). Before, SlotPilot asked for it after every heat and added all of them up, and every heat started at the line. Now the cars go on in the next heat from where they stopped, so leave them at their mark or put them there on their new lane. This holds for the race profiles you already have, without a change to them.
- **Ending a heat** before the time is up asks for the metre laps too, if it is a driver's last heat. Before, the heat was over without them.
- **Ending the race** before the time is up asks for the metre laps still missing (see [The metre lap](../race-control/practice-qualifying-race.md#the-metre-lap)). Before, nobody got one then.
- **A lap begun in one heat and completed in the next**, or completed rolling out after the time was up, still counts as a lap, but its time no longer does: not for best laps, records, averages or the consistency rating. Lists of laps mark it with "*".

### Race control in the race views

Logged in as race control, you can run a race, and a whole race day once it has begun, from every race view, also with a single monitor (see [Running the race from a display](../race-control/race-views.md#running-the-race-from-a-display)).

- **Buttons during a run**: they are there then too, under **Controls**. Displays without a login show none, as before.
- **A display that only shows**: links and presets you already have show the buttons too once race control is logged in there. For a TV, untick **Show race control's buttons** (see [A display that only shows](../race-control/race-views.md#a-display-that-only-shows)).
- **Show after the start** is new on the **Race** page: it opens one of your presets when you start (see [Show a race view after the start](../race-control/practice-qualifying-race.md#show-a-race-view-after-the-start)).

### Names of race control's buttons

Each button now says whether it acts on the heat or on the whole race (see [Race control's buttons](../race-control/practice-qualifying-race.md#race-controls-buttons)):

| In 0.3.0 | Now, for example |
|---|---|
| **Next heat**, **Next run** | **Start heat 2**, **Start group 2**, **Start Mia's run** |
| **End heat**, **End run** | **End heat 2**, **End group 2**, **End Mia's run** |
| **Discard heat** | **Discard heat 2** |
| **End with result** | **End race**, in a race in heats **End whole race** |
| **Restart**, **Discard** | **Restart race**, **Discard race**, in a race in heats **Restart whole race**, **Discard whole race** |

A qualifying in which everyone drives at once has only **End qualifying**: **End run** did the same.

### Penalties after a race in heats

A penalty or correction on a saved heat now changes the overall result and the table of the series too (see [A race in heats](../race-control/penalties-and-corrections.md#a-race-in-heats)). Before, only the heat changed. The update itself changes no result: where you gave one with an earlier version, the overall result follows with the next change to one of the heats.

### Certificates of a series

The date filled in is now that of the last race day driven. Before, it was the last one planned, also if it was still ahead.

### Discarding a qualifying

Discarding a qualifying with its result on screen now also drops its start order and its best laps. Before, the next race still started by them.

### Penalties for a false start

A penalty for a false start before the next heat now also counts if the service stops before that heat starts. Before, it was lost then.

### Rain and tires

- **Rain at random goes by average times** and comes at any moment (see [Rain at random](../race-control/fuel-and-pit-stops.md#rain-at-random)). Before, SlotPilot drew every few minutes whether it rains, so with the default settings it never rained in a race of 5 minutes. Your race profiles are converted, and it rains about as often and as long as before: a draw every 5 minutes with a chance of 20 % and rain for 2 to 5 minutes becomes 25 minutes of dry time and showers of 3.5 minutes on average, at least 2 minutes. A chance of 0 % becomes rain only when race control calls it.
- **Tires without tire wear**: a stop now changes the tires only if they are the wrong type for the weather (see [Tires in the rain](../race-control/fuel-and-pit-stops.md#tires-in-the-rain)). Before, every stop of at least the change time changed them and was announced as a tire change, also after a stop just for fuel.

### Speech output

Who speaks the announcements is now a table: the first entry that can speak a display's language does, and if it fails or takes too long, the next one (see [Who speaks](../race-control/announcements.md#who-speaks)). SlotPilot makes the table from your settings:

| **Who speaks the announcements?** before | The table now, from the top |
|---|---|
| **Automatic** | An entry for each language you had chosen a voice for, with that voice or eSpeak NG. Then Piper, eSpeak NG and the browser, each for all languages. |
| **Service** | The same without the browser. |
| **Browser** | The browser for all languages. Below it the entries of the service, switched off. |
| **Off** | The same as for **Automatic**, with **Speak announcements** switched off. |

A chosen voice that is no longer installed keeps its entry, with the status **voice missing**. The next entry speaks, as the first voice installed did before.

Where the entry **Piper** for all languages finds the voice of an entry above it, its status says **skipped: same voice as place 1**. Leave it in the table: it speaks if that voice is ever missing.

The muted events, the short forms, the pronunciations and **Prepare announcements ahead** stay as they were. The tab **Piper** is gone, since each entry has its voice; **Install voices** is now called **Piper voices**.

What may sound different:

- **On a slow computer**, such as a Raspberry Pi, the next entry may speak lap times in another voice. An entry now has 5 seconds; before, a display waited up to 15 seconds and nobody else spoke. If that happens often, raise **Next entry speaks after (seconds)**. Announcements prepared ahead are not affected.
- **When Piper or eSpeak NG fails**, the next entry speaks. Before, the display stayed silent.
- **A voice you install** speaks on open displays at once. Before, they had to be loaded again.
- **After Off**: 0.3.0 did not keep who had spoken before. Once you switch **Speak announcements** on, the whole table speaks, the browser last. Switch off the entries you do not want.

A display that was open during the update goes on speaking until you reload it, but never turns to the next entry.

### Programs that use the API

Programs that talk to SlotPilot's [API](../reference/api.md) may need changes.

Series and race evenings, which the API still calls so:

- **`GET /api/evenings`** also lists those only planned, whose `started_at` is `null`. `status` says where each stands.
- **`PUT /api/series/choice`** is gone: assign a single race with `POST /api/series/{id}/assign` once it is saved. The snapshot's `series_choice` is the series and round of the race evening under way.
- **`DELETE /api/evenings/{id}`** deletes the round of its series along with it. While the series is closed, it is refused with [`series_closed`](../reference/errors.md#series_closed); before, it was not.
- **A race evening is finished** once the result of its last section is left; its `status` is then `done`.
- **The CSV of a series** heads a race day without a name `Day 1` instead of `Round 1`.

Drivers and runs with more drivers than lanes:

- **Drivers of the next run**: the status has them in `field`, whatever kind of run is chosen, and the commands `add_entrants`, `remove_entrant`, `move_entrant` and `place_entrant` change them. `assign_lane` and `set_entrants` change the same list: a driver put on a second lane moves there, a lane the track does not have is refused with `unknown_lane`, and a driver listed twice with [`driver_twice`](../reference/errors.md#driver_twice) instead of `not_allowed`. A start that would leave drivers out is refused with [`drivers_without_lane`](../reference/errors.md#drivers_without_lane).
- **A qualifying whose drivers take turns** has its groups in the snapshot's `qualifying.plan`. Its penalties and corrections then have the run in `heat`, its end is the announcement `meeting_over` instead of `race_over`, and each group's end is `qualifying_group_over`. In saved results of a qualifying of several runs, entries have `runs` and events `run`, and `events.csv` has a last column `run` (see [the API](../reference/api.md)).
- **A practice whose drivers take turns** has everyone in the snapshot's `practice.standings`; `standings` stay those of the lanes. If the best driver has no lane at the end, that is announced as `meeting_over` with the driver instead of `race_over`. In its result, entries have `runs`, which may name a `car` of their own or say `without_car`, and events `run` (see [the API](../reference/api.md)).

Results:

- **The track of a result** has the `uuid` of the track profile and its `lanes` with their colours, and `GET /api/results/{id}` gives `own_track`, the track profile here it was driven on. `export.csv` has the new columns `track` and `track_uuid` before the laps: find columns by their names, not by their place.
- **A penalty or correction in a heat** also changes the overall result of its run. The answer says so in the new `overall`.
- **Tracks of another installation** have the id `foreign:` with their UUID in the statistics, if the result has one; without one it stays `foreign:` with the name.

Metre laps:

- **Marks per lap**: track profiles, the snapshot's `track` and results have `marks_per_lap` where the track profile sets it, and `enter_metre_laps` with a mark too large for it is refused with [`mark_too_large`](../reference/errors.md#mark_too_large). `laps` and `metre_lap` stay numbers of their own.
- **Metre laps in heats**: `enter_metre_laps` takes `null` for a lane where nothing is given; a number for a driver with more heats to come, also 0, notes where the car stands. `note_positions` does so between the heats. After `end_run` in a driver's last heat, the state is `metre_laps`, and the heat waits for `enter_metre_laps`. The overall standings' `metre_laps` is the metre lap after the driver's last heat, no sum any more.
- **An early end** with the metre laps: `end` takes the `metre_laps` still missing, by `driver` in a race in heats, else by `lane`. The meeting's `open_metre_laps` and the snapshot's `open_metre_lap_lanes` name them. Without them, `end` gives nobody a metre lap, as before.
- **Laps whose times do not count** are named by `laps_off_pace`. Leave their times out of whatever you work out from the lap times.

Profiles and chaos:

- **Race profiles** (`/api/races`) have `average_dry_s`, `average_rain_s`, `shortest_rain_s` and `shortest_dry_s` in `rain.random`, in place of `every_s`, `chance`, `shortest_s` and `longest_s`. A profile sent with the old fields is still taken and converted; one with both is refused with `invalid_profile`.
- **Chaos events** name all lanes of a [chaos button that lanes share](../race-control/track-profiles.md#chaos-buttons-and-switches) in the new `lanes`, in the announcement `chaos_called` (counting from 0) and in the events of saved results (counting from 1). It is there only for several lanes; `lane` is the first of them, as before. In `events.csv`, `lane` and `driver` then name them all.

Speech:

- **Speech settings** (`/api/settings/speech`) have `speak`, `entries` and `fallback_after_s` in place of `output` and `voices`. A change sent in the old form is refused with `bad_request`, and nothing is changed. The answer also has `paused`, the entries skipped after errors; its `seconds` are 0 while the service tries an entry again.
- **Deleting a voice** no longer changes the speech settings: an entry that names it stays.
- **`GET /api/speech`** takes `entry`, the entry of the table that is to speak. If the speech program fails or takes too long, the error is [`speech_failed`](../reference/errors.md#speech_failed) (503) instead of `internal` (500).
- **The status** has `speak`, `entries` and `fallback_after_s` in `speech`. `speaks` of an entry lists the languages it has a voice for. `output` and `voices` are still there for pages opened before the update, but deprecated: `output` is only what comes closest to the table, and `voices` is always empty.
- **`PUT /api/speech/prepare`** still takes a `voice` for each text, but no longer goes by it.
