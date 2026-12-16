# Operations

How the service is run and looked after: backup and restore, automatic backups, the service page and shutdown, the desktop tray, the packages, the online docs and the link check of the docs.

## Overview

Administrators back up the whole data folder into one ZIP file and restore it, by hand or from the backups the service makes on its own; the store's `backup.rs` and `auto_backup.rs` do the work, the server's `backup_api.rs` serves it and `BackupPage.svelte` shows it. The service page (`ui/src/ServicePage.svelte`, served by `service_api.rs`) shows how the service runs and restarts or stops it through one graceful shutdown path in `shutdown.rs`. The desktop tray (`slotpilot-tray`) starts the service as its child and talks to it over its pipes in the line protocol of `slotpilot-control`. The packages are built by the bash scripts in `packaging/`, the same way locally and in CI, and so are the online docs on GitHub Pages.

## Backup and restore

Administrators save everything in one ZIP file and restore it later.

### What a backup holds

`slotpilot-store/src/backup.rs` writes one ZIP with:

- `manifest.json` with format `slotpilot.backup` and version;
- the database, copied with `VACUUM INTO`;
- `tracks/`, `races/`;
- `photos/` (with `cars/`);
- `melodies/` (with `teams/`);
- `voices/`.

It never holds the speech cache or `backups/`.

A backup may leave out the voices (`Content`; the manifest then says `"voices": false`, written only then). Restoring such a backup keeps the voices there are.

`DatabaseCopy` takes the database copy apart from packing, so the database is held only while it is copied (`App::copy_database`). `App::backup_lock` keeps backups and restores apart.

### Restoring

`stage_restore` unpacks into a hidden folder in the data folder and checks everything first:

- manifest and version;
- safe paths;
- entry and size limits;
- the database whole by `PRAGMA quick_check` (`db::quick_check`, read-only, before it is opened: a file damaged past its first page opens all the same), then opens and migrates it;
- at least one usable track and race profile.

It also clears the journal and the firmware update kept (`forget_firmware_update`), so a job from the backup is never taken up.

`StagedRestore::apply` swaps the items in by renaming and undoes the steps if one fails. Before the first swap it writes the marker `.restoring.json` (`APPLYING_FILE`: the staged and old folders, what is swapped and what the backup has), removed once all is swapped.

`App::restore` (only in setup):

1. writes a safety backup to `<data dir>/backups/`;
2. swaps the open `Database` in the shared mutex for an in-memory one while the files move;
3. reopens it;
4. clears the speech cache and reloads profiles, setup choices and lanes.

Logins are those of the restored database, so the UI (`BackupPage.svelte`) asks to log in again if needed.

### Recovering an interrupted restore

At the start, before the database is opened (not from `reset-password`), the server's `main.rs` calls `recover_restore`:

- A marker left by a crash completes that restore: each item is moved out if still there, and the backup's moved in unless it is already. The start fails if that cannot be done.
- Hidden `.restore-*` and `.backup-*` folders older than `STALE_AFTER` (10 minutes), and those of the restore just completed, are removed.

This is tested with a crash after every rename.

### API

`backup_api.rs` serves:

- `GET /api/backup`;
- `POST /api/backup/restore` (raw ZIP body, streamed to a file, at most 2 GiB).

The routes for automatic backups are under [Automatic backups](#automatic-backups).

## Automatic backups

The service backs up on its own on a schedule or after each race, into `backups/` in the data folder or a folder of the administrators' choice.

### Settings

The store's `auto_backup.rs` holds the settings: `AutoBackupSettings`, kept as the `auto_backup` setting as JSON. Each missing field is taken from the defaults:

| Field | Meaning | Default |
| --- | --- | --- |
| schedule | daily at a local time, `weekly` with a `weekday`, or `off` | daily at `03:00` |
| `after_race` | back up after each race | on |
| `voices` | include the voices | off |
| `target` | `null` for `<data dir>/backups/`, else an absolute path such as a USB stick or a network drive the system has mounted, never made by the service | `null` |
| `keep` | how many to keep, 1–1000 | 10 |

The settings are `checked` before saving.

### State

What the backups did is in the table `auto_backup_state` (from a migration):

- `since`: the time of the update or of the database's making, so a backup planned before is not due at once;
- the last success with its file;
- the last failure with `target_missing` or `write_failed` and the system's words.

### When a backup is due

Pure functions decide:

- `due`: a backup is due when one was planned since the last that worked (by `latest_planned` on local wall-clock time from `local_time`, which asks SQLite's `localtime`), or a race ended with `after_race`. Never within 15 min of a failure.
- `notice`: `failed` while the last one failed; `outdated` when the last that worked, else `since`, is over 7 days old with a schedule; nothing when switched off.

### Files and pruning

Files are `slotpilot-auto-<UTC time>.zip` (`-2`, … within one second), written under a hidden `.slotpilot-auto-*.tmp` name and renamed (`AutoBackupJob`).

`prune_auto_backups` deletes only files of that name beyond `keep`, nothing else:

- oldest first by name;
- never the one just written, which counts as the newest;
- those named later than it (by a clock once ahead) before all others, since names come from the host clock, which may be behind (a Raspberry Pi without a clock before network time) or was ahead;
- also hidden files of that prefix over a day old.

### The check in the server

The server's `auto_backup.rs` has `check`, called every 30 s from `main.rs`, the first time at the start, so a backup missed while the computer was off follows then. It:

- backs up when one is due and `App::is_live` is false (never while a run runs, is paused or the start lights count down);
- notes it;
- prunes;
- sets the status's `backup` (`App::set_backup_notice`).

A race ended is a `Save` of a race or the overall result of a race in heats (`App::race_ended`, cleared by a backup that worked).

### API

`backup_api.rs` also serves:

- `GET`/`PUT /api/backup/auto`: the settings, `folder`, `folder_available`, last success and failure, `notice`, and `files`. `files` are the automatic backups in the folder and the `before-restore-*` ones in `backups/`, put in order by `order_backup_files` as pruning keeps them: newest first by name, but those named later than both the last backup that worked and the clock now (by a clock once ahead) after all others, marked `named_later`, which the page shows as a warning. Invalid settings give `invalid_backup_settings`.
- `POST /api/backup/auto/run`: back up at once (`not_in_setup` while live).
- `GET /api/backup/files/{name}` and `POST /api/backup/files/{name}/restore`: only names of the service's own backups (`unknown_backup`).

### UI

The backup page shows it, with the logic in `ui/src/lib/backup.ts`. Its tabs (`BACKUP_TABS`):

1. automatic backups, shown first, with their status and back up now;
2. backing up by hand;
3. restoring from an upload or one of the service's own files.

Race control shows the status's `backup` as a notice with a link to the page for administrators.

## Service page and shutdown

The service page (`/service`) lets administrators see how the service runs, read its last log lines, and restart or stop it. It is in the admin section's tools (`manage_service` in `permissions.ts`; `ui/src/ServicePage.svelte`, logic in `ui/src/lib/servicePage.ts`).

### Log buffer

`logging.rs` keeps the last `LOG_LINES` (200) lines the console filter lets through in a `LogBuffer`: a layer of its own, without colours, numbered by `seq`.

### API

`service_api.rs` (tag `service`, experimental, admins, also by API token) serves:

- `GET /api/service`: `ServiceStatus` with version, commit, `started_at`, `uptime_s`, `address`, `data_dir`, `log_dir`, `os`, `arch`, `memory_bytes` (from `memory-stats`, or null), `busy` (= not `App::in_setup`) and `supervised`;
- `GET /api/service/log` and `log.txt` (download);
- `POST /api/service/restart` and `/stop`: 202, then the shutdown; `shutting_down` 409 once one was asked for.

### Shutdown

`shutdown.rs` has one graceful path for the page, Ctrl-C, `SIGTERM` and `SIGHUP`:

- `Shutdown` is a watch the server waits on with `with_graceful_shutdown`, at most `SHUTDOWN_WAIT` 5 s (in `main.rs`). Then `Links::stop` ends every connection thread, each closing its controller, an OSRP device with `BYE`.
- `plan` decides how the process ends:
  - stop: 0;
  - restart: `EXIT_RESTART` 75 with `SLOTPILOT_SUPERVISED=1`, else `exec` of `current_exe` with the same arguments on Unix, else a new copy on Windows.
- `perform` does it after the listener is dropped.
- `bind_retrying` waits up to 5 s for a taken address.

### Keeping the computer awake

While the service is not in setup (`busy`), `keep_awake.rs` (`KeepAwake`, a thread of its own, from the same watcher that tells the tray `busy`) keeps the computer from sleeping through the `keepawake` crate:

- logind idle and sleep inhibitor, else idle only;
- `SetThreadExecutionState`;
- a power assertion.

A refusal is logged once and changes nothing else.

### UI

The page confirms each action with `confirmDialog` (stronger while `busy`), then follows the service (`nextPhase`): restarting until it answers with another `started_at`, stopping until it no longer answers, then stopped (`pollInterval`, `restartOverdue`). The log box (`.log-box`) and `button.danger` are global in `app.css`.

## Desktop tray

The desktop tray (`slotpilot-tray`) starts the service, shows how it runs and ends it with itself.

### Starting the service

The tray starts `slotpilot-server` as its child with the hidden flag `--control-stdin`, and with `--log-dir` and `--controller-log` as chosen in its menu (both `<data dir>/logs`). It talks to the service over its pipes, not over the HTTP API, so it needs no login.

### Control protocol

`slotpilot-control` holds what both sides agree on:

- The tray writes `stop`, `restart` or `log server|controller on|off` lines (`Command`).
- The service writes `slotpilot-control: …` lines (`Event`):
  - listening, with address and version;
  - busy;
  - how a log is;
  - the display address (`DisplayAddress` with a `lan::Reach`), before `Listening` and on every change: the setting changed (`display_address::follow`), or the network, looked at every 10 s;
  - stopping (`Stopping`, with `restart` when it is to be started again; `shutdown::stopping`). `restart` is written only when true, so a tray of an earlier version reads it as a stop, and a service of an earlier version's plain line reads as `restart: false`;
  - failed, with a reason.
- Unknown lines are ignored on both sides.

Never write anything else starting with that prefix to standard output, and print through `control::say`, since `println!` panics once the tray is gone.

### Ending and crashes

The end of the service's standard input means the tray is gone, so the service stops gracefully (the server's `control.rs`, at most 15 s, then outputs made safe and exit 1). The tray kills it after 20 s, also a service that said it stops on its own (as from the service page) and then hangs. How the tray treats the end of the service:

- A service that said it stops and then ends without exit code 0 or 75 (killed or failed) is shown stopped with a notice, never started again.
- A service that said it restarts (`Stopping { restart: true }`, as from the service page) is started again however it ends, not counted as a crash.
- Any other end without either code counts as a crash and is started again once, unless it crashed within 10 minutes before.

### Structure

- `machine.rs` (inputs to effects, with the time passed in) and `menu.rs` (state to menu) decide without I/O.
- `runtime.rs` runs them with `child.rs` and the `Desktop` trait:
  - `desktop_linux.rs`: ksni, kdialog or zenity, notifications and logind through zbus, no GTK;
  - `desktop_native.rs`: tray-icon, tao's event loop on the main thread, rfd.
- Its tests run the real service if it is built.

### Address for phones

The menu's address for phones is the service's `DisplayAddress` while its own service runs, else worked out with `lan::reach` (`phone_reach` in `runtime.rs`): a service of another start, or one too old to tell.

### Other starts and autostart

- A service of another start is found by asking `GET /api/about` (`probe.rs`) and left alone.
- `instance.rs` keeps one tray per data folder (`<data dir>/tray/`) and takes the wishes of other starts (open, `--quit`).
- `autostart.rs` writes:
  - on Linux, an XDG autostart entry (`slotpilot-tray.desktop`, with `$APPIMAGE` as the program in an AppImage);
  - on macOS, a launch agent (`io.github.element54.slotpilot.plist`);
  - on Windows, the registry's `Run` key (`SlotPilot`).

### Texts

Its texts are in `text.rs` in German and English by system language, worded as the UI's; keep them in step. The texts call the controller log “connector log”.

### Logs

The server's `logs.rs` (`Logs`):

- switches the log files (`FileLog`, a `reload` filter that lets nothing through while they are off) and the `ControllerLog`;
- tells the tray how each is before `Listening`, after each switch and when one cannot be written any more (it is then switched off; with `--control-stdin` a log that cannot be opened does not end the service, without it it does);
- deletes controller logs older than 30 days, by name and last write, only in the folder the tray names in `SLOTPILOT_CONTROL_LOG_DIR`, never in one only given with `--controller-log`.

The tray's `logs.rs` keeps the choice in `<data dir>/tray/settings.json` (not in the backup; whatever cannot be read gives the defaults: server log on, controller log off). While the service runs, it shows what the service says, not what was chosen.

### Trying it

To try it, set `SLOTPILOT_DATA_DIR`, `SLOTPILOT_ADDR` and `XDG_CONFIG_HOME` to scratch values, else it uses the real data and autostart.

## Packages

The packages are made by bash scripts in `packaging/` that run the same locally as in CI. Results go to `dist/packages/`, ignored by git.

### Building

`build.sh <target>` runs after the UI and the handbook are built. It stops if `ui/dist/index.html` or `docs/user/book/index.html` is missing, where a release build only warns. It builds the service and the tray and collects what every package carries (programs, licence, README, third-party notices) in `dist/stage/<target>/`, with `SLOTPILOT_REQUIRE_LICENSES=1`, so the server's build script fails instead of warning when it cannot list the crates' licences. From that folder these scripts make their packages:

- `archive.sh`
- `debian/build.sh`
- `appimage/build.sh`
- `windows/build.sh`
- `macos/build.sh`

A new notice goes into `build.sh` only.

Helpers:

- `version.sh` words the version for each package. A commit without the version's tag gives `0.1.0-dev.<time>.<commit>`, which sorts before the release.
- `fetch.sh` downloads tools with a fixed version and checksum only (Inno Setup, the AppImage runtime).

Linux programs are built on Ubuntu 22.04 for its glibc.

### mdBook

The handbook is built with mdBook 0.5.4:

- in the workflows, installed by `taiki-e/install-action` (the release archive, checked by the SHA-256 in the action's manifest);
- in the PKGBUILD, Arch's `mdbook` (a make dependency).

`check-mdbook.sh` stops when `mdbook --version` is another version than the entry `mdbook` in `crates/slotpilot-server/third-party/mdbook/packages.json`, whose licences the packages carry. The workflows run it after installing mdBook, the PKGBUILD before building the book, and `build.sh` whenever an `mdbook` is on the path.

### Rules for every package

- Autostart and the system service are off at first.
- Nothing ends or restarts SlotPilot during a race: Debian and Arch upgrades leave the running service alone, and the Windows installer stops when `slotpilot-tray --quit` fails or a program is in use.
- Data is never deleted unasked.

### Linux

`linux/` holds what the Debian packages, the AppImage and the PKGBUILD share (unit, settings, udev rule, menu entry), installed by `linux/install.sh`.

There are two Debian packages:

- `slotpilot`: the service with `slotpilot.service`, as the user `slotpilot` with the data in `/var/lib/slotpilot`;
- `slotpilot-desktop`: the tray.

The unit's comments say which hardening is left out because it would keep devices or Piper from working; `ProtectClock=` is one of them.

In the AppImage the service inherits the runtime's pipe from the tray, which keeps the image mounted until it has shut down, so never close inherited file descriptors when starting it.

### Windows and macOS

The Windows installer writes autostart exactly as `autostart.rs` does; keep the two in step, as the bundle identifier in `macos/Info.plist` with the launch agent's label.

### Tests

The tests are in `packaging/test/`; read their heads before running them:

- `deb.sh`;
- `arch.sh` in a container;
- `systemd.sh`;
- `windows.ps1` on throwaway machines only;
- `appimage.sh`, `macos.sh` and `archive.sh` with scratch folders;
- `smoke.sh`, which several of them call, checks the built-in UI and handbook.

With Wine, always set `WINEDLLOVERRIDES=winemenubuilder.exe=d`, else it writes menu entries into the real home folder.

## Online docs

The handbook and the API reference are also online on GitHub Pages, https://element54.github.io/slotpilot/, served from the branch `gh-pages`. Each version has a folder of its own:

| Folder | What | Updated |
| --- | --- | --- |
| `dev/` | the development version, of `main` | on every push to `main` |
| `v<major>.<minor>/` | a release, e.g. `v0.2/` | by each release of that minor version |
| `latest/` | the newest release | by each release that is not older than the one there and not a pre-release |

The root (`index.html`) leads to `latest/`, or to `dev/` while there is no release.

### What a folder holds

- The handbook, built with mdBook with the folder as its `site-url` (`/slotpilot/dev/`, …), so `404.html` works at any depth.
- The files in `docs/user/online/`, added only to these builds by setting `additional-css` and `additional-js` through mdBook's environment variables, never in `book.toml`, so the handbook in the service has none of them:
  - `online.css` in every folder: shows what is marked `online-only` (hidden elsewhere), such as the link from the API page to `api/`, which does not exist in the service (the link is still in the service's HTML, hidden, so the link check of that build leaves out `api/index.html`, see [Link check](#link-check));
  - `dev-notice.js` in `dev/` only: a notice at the top of every page that this is the development version, with a link to the same page in `latest/` once there is a release.
- `api/`: Swagger UI with that commit's `schemas/openapi.json`, set up as the service's `/api/docs` (`swagger-initializer.js` in `docs/user/online/`). Its files come from the same crate the service embeds them from (`utoipa-swagger-ui-vendored`, downloaded by `fetch.sh` with the checksum in `Cargo.lock`), with its licence, its notice and the notices in `crates/slotpilot-server/third-party/swagger-ui/`, which must be of the same version.
- `version.txt` (releases only): the version, which decides whether a release may replace `latest/`.

### The script

`packaging/pages.sh` does all of it, the same locally and in CI:

- `build <dev|vX.Y.Z> <out-dir>` builds the folders to publish: `dev/`, or `vX.Y/` and (unless a pre-release) `latest/`.
- `install <out-dir> <site-dir>` puts them into a copy of the files of `gh-pages`, each replacing the one there, and writes the root's `index.html`, `404.html` (that of the folder the root leads to) and `.nojekyll`.
- `publish <out-dir> <message>` does the same on the `gh-pages` of the remote and pushes the result as the branch's only commit, so the branch does not grow with every push to `main`. It pushes only over the commit it started from (`--force-with-lease`) and tries again when another run published meanwhile, so no folder is lost.

`PAGES_BASE` sets the path the site is served at (default `/slotpilot/`). To look at it locally, build and install into a folder named like that and serve its parent:

```sh
packaging/pages.sh build dev /tmp/pages/out
packaging/pages.sh install /tmp/pages/out /tmp/pages/site/slotpilot
python3 -m http.server -d /tmp/pages/site   # http://localhost:8000/slotpilot/
```

### The workflow

`.github/workflows/pages.yml` runs on every push to `main` and is called by `release.yml` after the release is published, so the docs of a version go out only with it. A build job builds the folders and checks their links and anchors with lychee (offline, with `lychee.toml`, its root the built site); a publish job, the only one allowed to push, publishes them. A newer push to `main` cancels the run of an older one; a release's run is never cancelled.

### Link check

CI checks the links and anchors between the docs with [lychee](https://lychee.cli.rs) 0.24, offline, in the handbook job of `ci.yml` after `mdbook build docs/user`. Links to other sites are not followed, since they break without a change here. From the repository root, after building the handbook:

```sh
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'
```

That checks the Markdown files at the root and in `docs/` (the handbook's sources too) and the built handbook's HTML; `osrp/`, `ui/`, `target/` and `dist/` are left out. The book's CSS is not checked: lychee takes its `data:` URIs for links.

The options are in `lychee.toml` at the root, which lychee reads from the folder it runs in, so CI and a local run are the same; `pages.yml` uses it too and replaces only its root folder with that of the built site. It:

- resolves root-relative links in the built handbook, where `/docs/` is the book itself, as the service serves it; only `404.html` has one (`<base href="/docs/">`);
- leaves out only the link from the API page to `api/index.html`, in the sources and the book, which only the online docs have.
