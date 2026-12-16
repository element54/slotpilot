# Logs

## Console log

The service prints the address it listens on and writes warnings and errors to the console (stderr). Start it with `-v` to see what happens as well (which controller was found, connected or lost and why, logins, race control's commands), `-vv` for details such as every pass from the track, and `-vvv` for everything, such as every change at the controller's inputs and outputs, including the libraries it uses. `RUST_LOG` overrides this, e.g. `RUST_LOG=slotpilot_server=debug,warn`. A pass that took more than 200 ms to show on a display is always logged as a warning; administrators see these times per display on the page for testing the track profile.

## Log files

With `--log-dir <folder>` the service also logs to a file per day there (`slotpilot.<date>.log`, the date in UTC); files older than 30 days are deleted. Without `--log-level` the file gets everything SlotPilot logs, and what the libraries it uses log at info level; `--log-level` sets a level (`error`, `warn`, `info`, `debug`, `trace`) or a list of targets such as `info,slotpilot_cc_legacy=trace`. The console keeps its own level from `-v` and `RUST_LOG`.

## Controller log

To keep a record of everything said with the track controller during a race, start the service with `--controller-log <folder>`. Each start writes a new file there, named after the start time in UTC, with one line per entry separated by tabs: the time on the computer, the controller's clock in milliseconds, and the text, which starts with the id of the track profile's device it is about (`[relays] …`). The text is either the bytes sent (`→`) and received (`←`) in hex or what the service made of them: connected, passes, input changes, chaos buttons, lost events, the clock samples taken (device time and round trip) and why a connection ended. A file begun while devices are connected (see [the tray](#logs-in-the-tray)) first names them (`connected already`). Since the controller is asked several times a second even when nothing happens, expect several megabytes per hour. The simulator writes nothing. The service never deletes files in a folder given with `--controller-log`; only the tray's own are deleted after 30 days.

## Logs in the tray

Two entries of the menu choose what the service writes to the folder `logs`:

- **Server log** (on at first): what the service does, as with [`--log-dir`](#log-files).
- **Connector log** (off at first): everything said with the track controllers, as with [`--controller-log`](#controller-log), e.g. to find out why one misbehaves. It takes several megabytes per hour; the simulator writes nothing. Files older than 30 days are deleted. Copy a recording you want to keep to another folder.

Both act at once, also during a race: the service goes on and the controllers stay connected. The choice is kept for the next start, in `tray/settings.json` in the data folder; it belongs to this computer and is not in a backup. The check mark shows whether the service really writes the log. If it cannot, e.g. because the disk is full, a message says so and SlotPilot goes on without that log. The entries are greyed out while a service runs that the tray did not start. What the service warns of on its console, and why it crashed, is always kept in `service-errors.txt`.
