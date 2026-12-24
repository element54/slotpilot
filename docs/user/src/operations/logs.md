# Logs

This page helps you find out what the service did and why something went wrong. It also explains the race control log, which records who did what in a race.

| Log | What it holds | Where |
|---|---|---|
| [Console log](#console-log) | Warnings, errors and, with `-v`, what happens | The console, the journal or `service-errors.txt` |
| [Log on the Service page](#log-on-the-service-page) | The last 200 lines of the console | **Admin** → **System** → **Service** |
| [Log files](#log-files) | The service's log, a file per day | A folder you choose, or the tray's `logs` folder |
| [Connector log](#connector-log) | Everything said with the track's devices | A folder you choose, or the tray's `logs` folder |
| [Race control log](#race-control-log) | Who started, ended or corrected what | **Race control** → **Race control log** |

The tray switches the log files on and off: see [Logs in the tray](#logs-in-the-tray).

To report a bug, download the [diagnostics package](#diagnostics-package): it holds all of these but the race control log in one file.

## Console log

The service prints the address it listens on when it starts, and writes warnings and errors to the console (stderr). Start it with `-v` and more to see more:

| Option | What the console shows |
|---|---|
| (none) | Warnings and errors. |
| `-v` | Also what happens: which device was found, connected or lost and why, logins, race control's commands. |
| `-vv` | Also details, such as every pass from the track. |
| `-vvv` | Everything, such as every change at a device's inputs and outputs, also what the libraries SlotPilot uses log. |

`--verbose` is the same as `-v`. The environment variable `RUST_LOG` overrides this, e.g. `RUST_LOG=slotpilot_server=debug,warn`.

A pass that took more than 200 ms to show on a display is always logged as a warning. Administrators see these times per display on **Test track profile**, under **Time until a pass shows** (see [Test track profile](hardware.md#test-track-profile)).

Where you find the console:

- **Started by hand in a terminal**: in that terminal.
- **The system service on Linux**: in the journal, `journalctl -u slotpilot`. Options such as `-v` go into `SLOTPILOT_OPTIONS` in `/etc/default/slotpilot` (see [Settings](installation/linux.md#settings)).
- **Started by the tray**: in `service-errors.txt`, see [Logs in the tray](#logs-in-the-tray).

## Log on the Service page

Administrators see the last 200 lines of the console on **Admin** → **System** → **Service**, under **Log**.

- With **Follow** ticked (the default), the box keeps the newest line in view.
- **Download log** saves the lines as a text file.

It shows what the console shows, so start the service with `-v` to see more there. See [The Service page](service-and-tray.md#the-service-page) for the rest of the page.

![The Log box on the service page with Follow and Download log, showing the last lines of the console; below it the diagnostics package with Replace names and addresses ticked.](../images/operations/logs-service-log.png)

## Diagnostics package

The diagnostics package is one ZIP file with what helps to find the cause of a bug. Administrators download it on **Admin** → **System** → **Service**, under **Log**:

1. Leave **Replace names and addresses** ticked, unless you know who gets the file.
2. Click **Download diagnostics package**.
3. Unpack the file and look through it.
4. Attach the ZIP file to your [bug report](https://github.com/element54/slotpilot/issues/new/choose).

SlotPilot itself sends the file nowhere.

What is in it:

| File | What it holds |
|---|---|
| `summary.txt` | Version, system, how SlotPilot was installed, start options, the devices and their state, and what was shortened or left out |
| `profiles/track.json`, `profiles/race.json` | The chosen track profile and race profile, without the logo |
| `logs/console.txt` | The last 200 lines of the console |
| `logs/slotpilot.<date>.log` | The [log files](#log-files) of the last 3 days, if the service writes any |
| `logs/service-errors.txt` | The tray's file of that name, if there is one |
| `logs/controller-<time>.log` | The newest [connector log](#connector-log), if there is one |

If a device misbehaves, switch the connector log on, let it happen again and then download the package.

The package stays below 25 MB, the most GitHub takes. Of large logs, only the newest lines get in; the first line of such a file says so.

Passwords, tokens, Wi-Fi keys, the key of the sign-up link, photos and logos are never in it, whether the box is ticked or not. `<removed>` stands in their place in the logs.

With **Replace names and addresses** ticked, which it is at every visit:

- Drivers, teams and users become `Driver 1`, `Team 1` or `User 2`, the same one always the same.
- The names given to OSRP devices become `device-name-1`, also those of devices that are gone or renamed since, as far as the logs in the package tell them.
- Addresses in the network, device addresses and names of computers become `ip-1`, `mac-1` or `host-1`.
- Your user name in the paths of folders becomes `home-user`.

What you called other things stays, because the logs cannot be understood without it: the names of the track profile, its devices and lanes, the race profile, runs, views and plugins. Only the names above are replaced within them, e.g. `Annas Keller` becomes `Driver 1s Keller`.

> **Warning:** Look through the file before you pass it on. SlotPilot replaces only the names it knows: misspelt names or those of deleted drivers may remain. So may a name that is also an ordinary word (`max`) or a word of the logs (`start`), a short code of only digits, and free text, such as the club in a profile's name.

## Log files

With `--log-dir <folder>`, the service also writes its log to a file per day in that folder, named `slotpilot.<date>.log` with the date in UTC. It keeps the newest 30 files and deletes older ones. The **Service** page shows the folder under **Log files**.

What the files get:

- Without `--log-level`: everything SlotPilot logs, and what the libraries it uses log at info level.
- With `--log-level`: a level (`error`, `warn`, `info`, `debug`, `trace`), or a list of targets such as `info,slotpilot_cc_legacy=trace`. `--log-level` needs `--log-dir`.

The console keeps its own level from `-v` and `RUST_LOG`.

> **Note:** For the system service on Linux, the folder must be below `/var/lib/slotpilot`, e.g. `SLOTPILOT_OPTIONS=--log-dir /var/lib/slotpilot/logs`.

## Connector log

The connector log records everything said with the track's devices, e.g. to find out why one misbehaves. Start the service with `--controller-log <folder>`. Each start writes a new file there, `controller-<time>.log` with the start time in UTC.

Each line holds three parts, separated by tabs:

1. the time on the computer (UTC, with milliseconds);
2. the device's clock in milliseconds, where the entry has one;
3. the text, starting with the id of the device in the track profile that it is about, e.g. `[relays] …`.

The text is one of two things:

- the bytes sent (`→`) and received (`←`), in hex;
- or what the service made of them: connected, passes, input changes, chaos buttons, events the device lost, the clock samples taken (device time and round trip) and why a connection ended.

A file begun while devices are already connected (see [Logs in the tray](#logs-in-the-tray)) first names them (`connected already`).

The values of settings sent to an OSRP device are left out, so that no secret ends up in the file. What the device itself says about its settings, such as the name of its Wi-Fi, is in it; it never says a password.

> **Note:** The file grows by several megabytes per hour. The simulator writes nothing. The service never deletes files in a folder given with `--controller-log`; only the tray's own are deleted after 30 days.

## Logs in the tray

When you use SlotPilot with the tray, its menu chooses what the service writes to the folder `logs` in the data folder. **Open log folder** in the menu opens it.

- **Server log** (on at first): what the service does, as with [`--log-dir`](#log-files).
- **Connector log** (off at first): everything said with the track's devices, as with [`--controller-log`](#connector-log). Switch it on to find out why a device misbehaves. It takes several megabytes per hour; the simulator writes nothing. Files older than 30 days are deleted, so copy a recording you want to keep to another folder.

Both switch at once, also during a race: the service goes on and the devices stay connected.

The choice is kept for the next start, in `tray/settings.json` in the data folder. It belongs to this computer and is not in a backup.

The check mark shows whether the service really writes the log. If it cannot, e.g. because the disk is full, a message says so ("The server log cannot be written" or "The connector log cannot be written") and SlotPilot goes on without that log. Switch it on again once the cause is gone.

The entries are greyed out while a service runs that the tray did not start.

What the service writes to its console – warnings, errors and why it crashed – is always kept in `service-errors.txt` in the same folder. When the service starts and that file is larger than 1 MiB, it begins anew.

## Lap log

SlotPilot keeps every lap driven on the track in its database, also those of runs you discard or restart, and passes that did not count. Runs with the simulator are left out. After an update it takes over the laps of the results saved before; you can race meanwhile. The laps are in every backup.

### Free driving

Laps driven while no run is under way are kept too: in setup, between runs or heats and after the end. They always have an unknown driver, team and car, as SlotPilot cannot know who drives, and they count for the track alone, never for records or a driver.

- A lap counts when a car passes the line twice, no sooner than the lane's minimum lap time and no later than three times its usual lap time. After longer the car stood, and the next lap begins.
- Pauses, the entry of metre laps and the pages that test the track or a connection leave no laps.

Administrators switch this off with **Count free driving** on [The Results & printing page](../race-control/results-and-analysis.md#the-results--printing-page).

### If the laps cannot be written

If they cannot be written, e.g. because the disk is full, race control sees "The laps driven cannot be written to the lap log right now." The run and its result go on without them. SlotPilot keeps trying, and the message goes away once it works again.

## Race control log

The race control log records who did what, and when:

- who started, paused, resumed, ended, restarted or discarded runs, and who continued or discarded one after a crash;
- who called chaos or the weather and changed drivers;
- who gave or took back penalties and corrections;
- who deleted results;
- who marked a lane ready or not ready by hand, and which lanes were not ready when race control started anyway (see [Ready to start](../race-control/practice-qualifying-race.md#ready-to-start)).

Race control and administrators open it under **Race control** → **Race control log**.

Each entry shows the **Time**, **Who** gave the command, the **Action**, the **Run**, what it is **About** and **Details**. Entries stay even when the run, result or user is deleted.

- A command given with an API token shows the token's name with "(API token)".
- A command given while race control is open to everyone shows "without a login" (see [Login settings](users-and-tokens.md#login-settings)).

By default the entries are kept for good. An administrator can limit that under **How long entries are kept** on the same page:

1. Tick **Delete entries after some time**.
2. Enter **Keep for (days)** (1 to 3650).
3. Click **Save**.

Older entries are then deleted at once, and from then on by the service itself. Single entries cannot be deleted.
