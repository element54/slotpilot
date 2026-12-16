# Service and tray

## In the desktop's tray

`slotpilot-tray` runs SlotPilot from the tray (the menu bar on macOS), without a console. It starts `slotpilot-server`, which it looks for in its own folder and then in `PATH`, and ends it when it ends itself, also after a crash or when you log out.

Its menu shows whether the service runs, opens race control, names the address for phones as the service says it (see [the address for displays](network.md); a click opens the view chooser there, which shows links and QR codes), opens the folders of the log files and the data, switches the [logs](logs.md#logs-in-the-tray) and the start at login on and off, restarts the service and quits. During a run, restarting and quitting ask first. When an administrator stops the service on its page, the tray stays and offers to start it again. After a crash it starts the service again once, not a second time within ten minutes. A service that already runs at the address and was not started by the tray is left alone: the tray opens it in the browser but does not restart or end it.

The tray hands its environment to the service, so `SLOTPILOT_ADDR` and `SLOTPILOT_DATA_DIR` work as without it. The log files of both are in `logs` in the data folder. Starting the tray a second time opens race control; `slotpilot-tray --quit` ends the one that runs and waits for it (exit code 1 if it goes on, e.g. because of a run).

On Linux the desktop must show tray icons (StatusNotifierItem), as KDE Plasma does; GNOME needs the extension "AppIndicator and KStatusNotifierItem Support". Without it the service runs all the same, and a notification says so; starting SlotPilot again opens race control. On Windows and macOS the tray has been tested by automatic tests only so far.

## Opening a browser after the start

Administrators choose under Admin → Settings → Browser settings what the service opens once it has started: nothing, the start page (the default, also for an installation that never saved this setting), or a saved view. It opens in the default browser of the machine the service runs on (`xdg-open` on Linux, `open` on macOS, the URL handler on Windows); on a machine without a display this fails and is only logged. A saved view that was deleted since opens the start page instead. Start the service with `--no-browser` to open nothing whatever the setting says, e.g. while developing; the system service (`slotpilot.service`) does so. The tray starts the service without it and opens nothing itself when it starts, also at login: the setting decides.

## Stopping and restarting the service

Ctrl-C, `SIGTERM` or `SIGHUP` (the terminal it runs in closed) stops the service gracefully: it takes no new connections, lets answers under way go out and closes the track controllers, so an OSRP device gets `BYE`, switches its outputs off and is free at once. Administrators also stop and restart it on the service page in the browser (admin section, tools), which shows how it runs (version, start time, uptime, address, data and log folders, system, memory use) and the last lines of its console log, live and as a download. A stopped service can only be started again on its computer. A run under way is interrupted by either and offered for recovery at the next start.

While a run is under way (from the start lights until race control is back in setup, a pause included) the service keeps the computer it runs on from going to sleep: on Linux with a logind inhibitor lock (`systemd-inhibit --list` shows it), on Windows by telling the system it is in use, on macOS with a power assertion. The display is not kept on by it; race views in a browser keep their own screen awake. Where the system does not allow it, the run goes on and the log says so once.

A restart is left to a supervisor if there is one: with the environment variable `SLOTPILOT_SUPERVISED=1` (`slotpilot-tray` and the packages' systemd unit do; set it for a unit or similar of your own that restarts the service), the service ends with exit code **75** and the supervisor starts it again; restart it on that code, e.g. with `Restart=on-failure` and `RestartForceExitStatus=75` in a systemd unit. Without the variable the service starts itself again with the same arguments: on Linux and macOS it replaces itself in the same process (so it also works under systemd without the variable), on Windows it starts a new copy and ends. A stop always ends with exit code 0. On starting, the service waits up to 5 seconds for its address while another program still holds it.
