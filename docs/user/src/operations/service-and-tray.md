# Service and tray

This page explains how SlotPilot runs and how you start, stop and restart it.

- [In the desktop's tray](#in-the-desktops-tray) and [start at login](#start-at-login)
- [Opening a browser after the start](#opening-a-browser-after-the-start)
- [The Service page](#the-service-page) in the browser
- [Stopping and restarting the service](#stopping-and-restarting-the-service)
- [Keeping the computer awake](#keeping-the-computer-awake)
- [Running the service in a console](#running-the-service-in-a-console)

SlotPilot consists of two programs:

- **The service** (`slotpilot-server`) counts the laps, talks to the track's devices and serves every page in the browser. It must run whenever you race.
- **The tray** (`slotpilot-tray`) starts the service on a desktop, shows how it runs and ends it again. When you start **SlotPilot** from the menu, you start the tray.

On a computer without a desktop, the service runs alone as a [system service](installation/linux.md#as-a-system-service-without-a-desktop), or you start it [in a console](#running-the-service-in-a-console).

## In the desktop's tray

The tray is SlotPilot's icon in the desktop's notification area (the menu bar on macOS). It runs the service without a console. It starts the service, and ends it when it ends itself, also when you log out.

Its menu has these entries:

| Entry | What it does |
|---|---|
| The first line | Says how the service is, e.g. "The service is running" or "The service is running – a run is under way". |
| **Open race control** | Opens the start page in the browser. |
| **Address for phones: …** | The address phones and displays reach SlotPilot at. A click opens **Set up a display** at that address, with its links and QR codes. See [Network and display address](network.md). |
| **Open log folder** | Opens the folder of the log files. |
| **Open data folder** | Opens the [data folder](installation.md#where-the-data-is). |
| **Server log**, **Connector log** | Switch the log files on and off. See [Logs](logs.md#logs-in-the-tray). |
| **Start at login** | Starts SlotPilot whenever you log in. See [Start at login](#start-at-login). |
| **Restart** | Restarts the service. When it is down, the entry is **Start the service**. |
| **Quit** | Ends the service and the tray. |

While a run is under way or the start lights count down, **Restart** and **Quit** ask first: the run is interrupted and offered for recovery after the next start. On Linux without `kdialog` or `zenity`, the question comes as a notification with buttons; left unanswered for 2 minutes, it counts as no.

What else the tray does:

| Situation | What the tray does |
|---|---|
| **After a crash** | It starts the service again once and says so. If the service crashed in the 10 min before, it leaves it stopped. |
| **When an administrator stops the service** on the [Service page](#the-service-page) | The tray stays and offers **Start the service**. |
| **A service that already runs** at the address and was not started by the tray (e.g. the system service) | It leaves it alone. The first line says "The service is running, started outside this menu"; the tray opens it in the browser but does not restart or end it. |
| **Starting SlotPilot a second time** | It opens race control in the browser instead of a second tray. |
| **Settings in the environment**, such as `SLOTPILOT_ADDR` and `SLOTPILOT_DATA_DIR` | It hands them on to the service, so they work as without the tray. |

`slotpilot-tray --quit` ends the tray that runs, with its service, and waits until it has ended. It ends with exit code 1 if SlotPilot goes on, e.g. because you declined to end a run, or at once while the tray asks whether to restart during a run. `slotpilot-tray --version` prints its version.

> **Note:** So far the tray has been tried on KDE Plasma and on Windows; on macOS it is not tested.

### Desktops without tray icons

On Linux the desktop must show tray icons (StatusNotifierItem), as KDE Plasma does. GNOME needs the extension "AppIndicator and KStatusNotifierItem Support".

Without it, the service runs all the same and a notification says so. Race control then works in the browser:

- starting SlotPilot again opens it;
- an administrator can stop the service on the **Service** page.

## Start at login

**Start at login** in the tray's menu starts SlotPilot whenever you log in. It is off at first; on Windows the installer offers to switch it on.

At login the tray starts the service as usual, and the service opens the browser as the [browser setting](#opening-a-browser-after-the-start) says. If SlotPilot already runs, nothing happens.

- **AppImage**: put the file where it can stay before you switch this on.
- **macOS**: leave the app in **Applications**; the entry starts it from there.
- **Archives**: the entry starts the program in the folder you unpacked.

## Opening a browser after the start

Once the service has started, it can open race control and race views in a browser on the computer it runs on. Administrators choose what it opens:

1. Open **Admin** → **System** → **Browser settings**.
2. Under **Open on this machine after the service starts**, tick what is to open:
   - **Start page** (ticked by default), and
   - any number of presets, one box each (**Preset “…”**). Presets are saved under **Set up a display**.

   Tick nothing to open nothing.
3. Click **Save**.

![The Browser settings page with a box for the start page and one for each of two presets, to tick what opens after the service starts; the start page and the preset Club room TV are ticked.](../images/operations/browser-settings.png)

Each ticked page opens once in the default browser of the computer the service runs on, the start page first, a moment apart. Whether they come as tabs of one window or as windows of their own is up to the browser. SlotPilot does not place them on particular screens.

> **Note:**
>
> - On a computer without a display, opening the browser fails and is only logged.
> - A preset that was deleted since is skipped; the log says so.
> - The tray itself opens nothing when it starts, also at login: the setting decides.
> - Started with the option `--no-browser`, the service opens nothing whatever the setting says. The system service starts it that way.

## The Service page

Administrators see how the service runs, read its log and restart or stop it on **Admin** → **System** → **Service**.

![The service page: the status with version, the button to check for a new one, start, running time, address, data folder, system and memory, the Restart and Stop buttons, and the start of the log.](../images/operations/service-page.png)

The page has three parts:

- **Status**: the **Version**, when it **Started**, how long it is **Running for**, the address it **Listens on**, the **Data folder**, the folder of the **Log files** if it writes any, the **System** and the **Memory** it uses. A line says when a run is under way. **Check for a new version** beside the version looks for a newer SlotPilot on the internet, see [Checking for a new version](updates.md#checking-for-a-new-version).
- **Restart and stop**: the buttons **Restart** and **Stop**. Each asks first, and warns more strongly while a run is under way.
- **Log**: the last lines of the console log, see [Log on the Service page](logs.md#log-on-the-service-page), and the **Diagnostics package**, one file to attach to a bug report, see [Diagnostics package](logs.md#diagnostics-package).

After **Restart**, the page waits until the service is back and says "The service is running again." After **Stop**, it says that the service has stopped.

> **Warning:** A stopped service can only be started again on its computer, not from the browser: from the tray's menu, with `sudo systemctl start slotpilot` for the system service, or in the console.

## Stopping and restarting the service

You stop the service in one of these ways:

- **Quit** in the tray;
- **Stop** on the **Service** page;
- **Ctrl** + **C** in its console;
- `sudo systemctl stop slotpilot` for the system service.

Each way stops it gracefully: it takes no new connections, lets answers under way go out and closes the track's devices. An OSRP device then switches its outputs off and is free at once.

A run under way is interrupted by a stop or a restart and offered for recovery at the next start.

How a restart works depends on how the service runs:

- **In the tray** and **as the system service**, the tray or systemd starts it again.
- **In a console**, it starts itself again with the same options.

When the address is still taken while the service starts, e.g. right after a restart, it waits up to 5 s for it.

### Your own system unit

If you run the service under a systemd unit or another supervisor of your own, set the environment variable `SLOTPILOT_SUPERVISED=1`. Then:

- For a restart, the service ends with exit code **75** and leaves the start to the supervisor. Restart it on that code, e.g. with `Restart=on-failure` and `RestartForceExitStatus=75` in a systemd unit.
- A stop always ends with exit code 0.

The unit the packages bring, `slotpilot.service`, does all of this already.

## Keeping the computer awake

While a run is under way, the service keeps the computer it runs on from going to sleep. A run counts as under way from the start lights until race control is back in setup, a pause included.

The display is not kept on by it; race views in a browser keep their own screen on (see [Race views](../race-control/race-views.md#opening-a-view)).

> **Note:** Where the system does not allow it, the run goes on and the log says so once. On Linux, `systemd-inhibit --list` shows the lock while a run is under way.

## Running the service in a console

You can start the service without the tray, e.g. on a server or to try something:

```sh
slotpilot-server            # start the service
slotpilot-server -v         # start it and log more
slotpilot-server help       # list the options (also --help)
```

It prints the address it listens on; open it in a browser. **Ctrl** + **C** stops it.

| Option | What it does |
|---|---|
| `-v`, `-vv`, `-vvv` (or `--verbose`, repeated) | Logs more on the console. See [Logs](logs.md). |
| `--log-dir <folder>` | Also writes the log into a file per day in that folder. See [Log files](logs.md#log-files). |
| `--log-level <level>` | What the log files get. Needs `--log-dir`. See [Log files](logs.md#log-files). |
| `--controller-log <folder>` | Writes everything said with the track's devices to a new file in that folder. See [Connector log](logs.md#connector-log). |
| `--no-browser` | Opens no browser after the start, whatever the [browser settings](#opening-a-browser-after-the-start) say. |
| `--skip-update-backup` | Changes the database of an older version without the backup made before. Only for when that backup fails, see [If the backup fails](updates.md#if-the-backup-fails). Also for `reset-password`. |

| Environment variable | What it does | Default |
|---|---|---|
| `SLOTPILOT_ADDR` | The address and port to listen on. See [Network and display address](network.md#where-the-service-listens). | `0.0.0.0:8080` |
| `SLOTPILOT_DATA_DIR` | The [data folder](installation.md#where-the-data-is). | per system |
| `SLOTPILOT_PIPER` | The Piper program for spoken announcements. | `piper` on the path |
| `SLOTPILOT_ESPEAK` | The eSpeak NG program for spoken announcements. | `espeak-ng` on the path |
| `SLOTPILOT_VOICES_URL` | Where the voice list and the Piper voices are downloaded from. See [Installing voices](../race-control/announcements.md#installing-voices). | the official Piper voice collection |
| `SLOTPILOT_SUPERVISED` | `1`: a supervisor restarts the service, see [your own system unit](#your-own-system-unit). | not set |
| `RUST_LOG` | What the console logs, overriding `-v`. See [Console log](logs.md#console-log). | not set |
| `SLOTPILOT_UI_DIR` | Serves the browser pages from this folder instead of those built into the service; for development. | not set |
| `SLOTPILOT_DOCS_DIR` | Serves the handbook from this folder instead of the one built into the service; for development. | not set |

Options that take a value may also be written as `--log-dir=<folder>`.

`slotpilot-server reset-password <user>` gives a user a new password; see [Forgotten password](users-and-tokens.md#forgotten-password).
