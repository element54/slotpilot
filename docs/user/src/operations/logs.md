# Logs

This page helps you find out what the service did and why something went wrong: on the console, on the **Service** page, in log files and in a recording of everything said with the track's devices. It also explains the race control log, which records who did what in a race.

## Console log

The service prints the address it listens on when it starts, and writes warnings and errors to the console (stderr). Start it with `-v` and more to see more:

| Option | What the console shows |
|---|---|
| (none) | Warnings and errors. |
| `-v` | Also what happens: which device was found, connected or lost and why, logins, race control's commands. |
| `-vv` | Also details, such as every pass from the track. |
| `-vvv` | Everything, such as every change at a device's inputs and outputs, also what the libraries SlotPilot uses log. |

The environment variable `RUST_LOG` overrides this, e.g. `RUST_LOG=slotpilot_server=debug,warn`.

A pass that took more than 200 ms to show on a display is always logged as a warning. Administrators see these times per display on **Test track profile**, under **Time until a pass shows** (see [Test track profile](hardware.md#test-track-profile)).

Where you find the console:

- **Started by hand in a terminal**: in that terminal.
- **The system service on Linux**: in the journal, `journalctl -u slotpilot`. Options such as `-v` go into `SLOTPILOT_OPTIONS` in `/etc/default/slotpilot` (see [Settings](installation/linux.md#settings)).
- **Started by the tray**: in `service-errors.txt`, see [Logs in the tray](#logs-in-the-tray).

## Log on the Service page

Administrators see the last 200 lines of the console on **Admin** → **Tools** → **Service**, under **Log**. With **Follow** ticked (the default), the box keeps the newest line in view, and **Download log** saves the lines as a text file. It shows what the console shows, so start the service with `-v` to see more there. See [The Service page](service-and-tray.md#the-service-page) for the rest of the page.

![The Log box on the service page with Follow and Download log, showing the last lines of the console.](../images/operations/logs-service-log.png)

## Log files

With `--log-dir <folder>`, the service also writes its log to a file per day in that folder, named `slotpilot.<date>.log` with the date in UTC. It keeps the newest 30 files and deletes older ones.

What the files get:

- Without `--log-level`: everything SlotPilot logs, and what the libraries it uses log at info level.
- With `--log-level`: a level (`error`, `warn`, `info`, `debug`, `trace`), or a list of targets such as `info,slotpilot_cc_legacy=trace`. `--log-level` needs `--log-dir`.

The console keeps its own level from `-v` and `RUST_LOG`. The **Service** page shows the folder under **Log files**.

For the system service on Linux, the folder must be below `/var/lib/slotpilot`, e.g. `SLOTPILOT_OPTIONS=--log-dir /var/lib/slotpilot/logs`.

## Connector log

The connector log records everything said with the track's devices, e.g. to find out why one misbehaves. Start the service with `--controller-log <folder>`. Each start writes a new file there, `controller-<time>.log` with the start time in UTC.

Each line holds three parts, separated by tabs:

1. the time on the computer (UTC, with milliseconds);
2. the device's clock in milliseconds, where the entry has one;
3. the text, starting with the id of the device in the track profile that it is about, e.g. `[relays] …`.

The text is either the bytes sent (`→`) and received (`←`) in hex, or what the service made of them: connected, passes, input changes, chaos buttons, events the device lost, the clock samples taken (device time and round trip) and why a connection ended. A file begun while devices are already connected (see [Logs in the tray](#logs-in-the-tray)) first names them (`connected already`). The values of settings sent to an OSRP device are left out, so that no secret ends up in the file.

The file grows by several megabytes per hour. The simulator writes nothing. The service never deletes files in a folder given with `--controller-log`; only the tray's own are deleted after 30 days.

## Logs in the tray

When you use SlotPilot with the tray, its menu chooses what the service writes to the folder `logs` in the data folder. **Open log folder** in the menu opens it.

- **Server log** (on at first): what the service does, as with [`--log-dir`](#log-files).
- **Connector log** (off at first): everything said with the track's devices, as with [`--controller-log`](#connector-log). Switch it on to find out why a device misbehaves. It takes several megabytes per hour; the simulator writes nothing. Files older than 30 days are deleted, so copy a recording you want to keep to another folder.

Both switch at once, also during a race: the service goes on and the devices stay connected. The choice is kept for the next start, in `tray/settings.json` in the data folder; it belongs to this computer and is not in a backup. The check mark shows whether the service really writes the log. If it cannot, e.g. because the disk is full, a message says so ("The server log cannot be written" or "The connector log cannot be written") and SlotPilot goes on without that log. Switch it on again once the cause is gone. The entries are greyed out while a service runs that the tray did not start.

What the service writes to its console – warnings, errors and why it crashed – is always kept in `service-errors.txt` in the same folder. When the service starts and that file is larger than 1 MB, it begins anew.

## Race control log

The race control log records who started, paused, ended or discarded runs, gave or took back penalties and corrections, and deleted results, and when. Race control and administrators open it as **Race control log** in the menu, under **Race control**.

Each entry shows the **Time**, **Who** gave the command, the **Action**, the **Run**, what it is **About** and **Details**. A command given with an API token shows the token's name with "(API token)", one given while race control is open to everyone shows "without a login" (see [Login settings](users-and-tokens.md#login-settings)). Entries stay even when the run, result or user is deleted.

By default the entries are kept for good. An administrator can limit that under **How long entries are kept** on the same page: tick **Delete entries after some time**, enter **Keep for (days)** (1 to 3650) and click **Save**. Older entries are then deleted at once and from then on by the service itself; single entries cannot be deleted.
