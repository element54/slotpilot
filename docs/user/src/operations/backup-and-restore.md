# Backup and restore

This page helps you keep a copy of everything SlotPilot holds, have the service back up by itself, and bring a backup back, also on another computer.

Everything is on **Admin** → **System** → **Backup**, for administrators. It has three tabs:

- **Automatic backups**: see [Automatic backups](#automatic-backups);
- **Back up**: see [Backing up by hand](#backing-up-by-hand);
- **Restore**: see [Restoring a backup](#restoring-a-backup).

## What a backup holds

A backup is one ZIP file with everything in the [data folder](installation.md#where-the-data-is) that belongs to your track:

- the database: users, drivers, cars, teams, results, race series and race days, settings, presets, API tokens and the allowed web addresses;
- the track profiles with their logos, the logos of other clubs' tracks that came with a [series package](../race-control/series-at-several-tracks.md), and the race profiles;
- the driver photos, car images, the slide show's own images and the [logo for printouts](../race-control/results-and-analysis.md#logo-for-printouts);
- the winner melodies of drivers and teams;
- the extension packages, uploaded or made here, with their themes, [certificate designs](certificate-designs.md), [layouts](../race-control/own-layouts.md) and [plugins](plugins.md), the plugins' settings and approval, and which parts are switched off;
- the speech voices (automatic backups only if you choose so, see below).

It does not hold:

- the themes, race view designs and certificate designs that come with SlotPilot;
- the log files;
- the tray's own settings (which logs it writes);
- files the speech output prepared ahead (made anew when needed);
- the backups themselves.

## Backing up by hand

1. Open **Admin** → **System** → **Backup** and the **Back up** tab.
2. Click **Download backup**.

The browser saves the file, named after when it was made, e.g. `slotpilot-backup-20261206T183000Z.zip` (the time in UTC). Keep it somewhere other than the computer the service runs on.

## Automatic backups

The service also backs up by itself into a folder. By default it does so every day at 03:00 and after each race that ended, into the folder `backups` in the data folder.

![The Automatic backups tab: where the backups go, the last backup and Back up now, and the settings When, Time, after each race, with the speech voices and the folder.](../images/operations/backup-automatic.png)

The **Automatic backups** tab shows:

- where the backups go;
- when the last one was written ("Last backup: …");
- if one failed, when and why ("Last failure: …").

**Back up now** writes one at once, outside a run.

Under **Settings** on that tab:

| Setting | What it does | Default |
|---|---|---|
| **When** | **Daily** or **Weekly** (then also the **Day**) at a **Time** (local time, HH:MM), or **Not by the clock**. | **Daily** at 03:00; for **Weekly**, the **Day** is Monday |
| **Also after each race that ended** | Backs up after every race, and after the overall result of a race in heats. | on |
| **With the speech voices (may be large)** | Puts the installed voices into the backup. | off |
| **Folder** | Where the backups go. Empty: `backups` in the data folder. Otherwise a full path, e.g. a USB stick or a network drive the system has mounted: `/mnt/nas`, `E:\Backup` or `\\nas\backup`. SlotPilot does not connect to network drives itself. | empty |
| **Automatic backups to keep** | How many of its own backups the service keeps, 1 to 1000. | 10 |

Click **Save** to keep them.

How automatic backups behave:

- **Never during a run**: a backup that falls due during a run, a pause or the start lights' countdown waits until the run is over.
- **Catching up**: a backup missed while the computer was off follows at the next start.
- **Names**: the files are named `slotpilot-auto-<time>.zip` (the time in UTC).
- **Cleaning up**: beyond the number to keep, the service deletes its oldest automatic backups, and nothing else in the folder.
- **Before an update**: when a new version of SlotPilot changes the database, it first writes a backup of the same kind into this folder, as `slotpilot-before-update-<time>.zip`; the newest 3 of these stay, whatever the number to keep. See [The backup before an update](updates.md#the-backup-before-an-update).
- **Before an import**: the service writes a backup before it [imports data](data-import.md) of another race program, before it undoes such an import and before it takes over a [series package](../race-control/series-at-several-tracks.md) of another club, as `backups/before-import-<time>.zip` in the data folder. It never deletes these; delete old ones yourself. They hold no speech voices.
- **After a failure**: it tries again 15 min later at the earliest.

Race control shows a notice in two cases. Administrators find a link to the backup page in it.

- The last automatic backup failed, for example because the USB stick was not plugged in: "The last automatic backup failed."
- The last backup is more than 7 days old while a schedule is set: "The last backup is more than 7 days old."

> **Note:** The system service on Linux may write only to its data folder. To back up into another folder, allow it with `sudo systemctl edit slotpilot` and these lines, then restart the service:
>
> ```ini
> [Service]
> ReadWritePaths=/mnt/nas
> ```

## Restoring a backup

A restore replaces everything – database, profiles, photos, melodies, extensions and voices – with the contents of the backup. It is possible only in setup: no run under way, no start lights counting down and no interrupted run offered.

![The Restore tab of the Backup page with a backup file chosen, the confirmation tick box, the Restore button and the list of the service's own backups below.](../images/operations/backup-restore.png)

To restore a file you have:

1. Open **Admin** → **System** → **Backup** and the **Restore** tab.
2. Click **Choose backup file (ZIP) …** and pick the file.
3. Tick **I understand that everything here will be replaced.**
4. Click **Restore** and confirm.

To restore one of the service's own backups, find it in the list **Backups** on the same tab and click **Restore** in its row. The list shows:

- the automatic backups (kind **Automatic**);
- the backups made before an update changed the database (kind **Before an update**), in the folder of the automatic backups;
- the backups made before a [data import](data-import.md), before undoing one or before importing a [series package](../race-control/series-at-several-tracks.md) (kind **Before an import**);
- the copies made before earlier restores (kind **Before a restore**).

**Download** saves a copy of one.

What happens:

1. The service checks the whole backup before it changes anything. It refuses a file that is no SlotPilot backup, is damaged or holds no usable track and race profile, and a backup made by a newer SlotPilot. Backups of SlotPilot 0.1.0 and later are taken over; one made before 0.1.0 is refused (see [Updating from a version before 0.1.0](updates.md#updating-from-a-version-before-010)). A backup may be up to 2 GiB.
2. Before replacing anything, the service saves the current state as `backups/before-restore-<time>.zip` in the data folder. These copies are never deleted by the service; delete old ones yourself.
3. Afterwards the page says which backup was restored and where the previous state is kept.
4. Users and logins come from the backup. If your login is not part of it, the page asks you to log in again (**Log in**).

A backup without voices keeps the voices that are installed.

Backups of SlotPilot 0.1.0 hold less than those of newer versions: restoring one removes the extension packages and the logo for printouts (see [Backups made by 0.1.0](updates.md#backups-made-by-010)).

The design chosen for certificates comes from the backup too. If the backup does not hold that design of your own, certificates are offered in **Classic** until it is back or another design is chosen.

> **Note:** API tokens come from the backup too. Check the token list afterwards, see [Revoking and expiry](users-and-tokens.md#revoking-and-expiry).

### Moving to another computer

To move SlotPilot to another computer, or from the desktop to the system service, use a backup instead of copying the data folder:

1. On the old computer, click **Download backup** (see [Backing up by hand](#backing-up-by-hand)).
2. Install SlotPilot on the new computer and create the [first administrator](users-and-tokens.md#the-first-administrator) there.
3. Restore the backup on the new computer (see [Restoring a backup](#restoring-a-backup)) and log in with a user from the backup.

## An interrupted restore

If the computer crashes or loses power in the middle of a restore, the service finishes that restore at its next start, before it opens anything else. Its log then says "completed the restore of a backup that was cut off".

If it cannot finish it, the service does not start and says why. The state from before the restore is still in the `backups` folder as `before-restore-<time>.zip`.

Leftovers of backups and restores that were cut off are cleaned up at the start as well.
