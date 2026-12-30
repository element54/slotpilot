# Operations

How the service is run and looked after: backup and restore, automatic backups and the backup before an update, the temporary files a crash leaves, the service page and shutdown, logging, the browser after the start, the address for displays, the desktop tray, the packages, the online docs and the link check of the docs. The code is in the store and the server (`crates/slotpilot-store/src/`, `crates/slotpilot-server/src/`), the tray (`crates/slotpilot-tray/`) and `crates/slotpilot-control/`, the pages in `ui/src/`, and the scripts in `packaging/`.

Sections:

- [Overview](#overview)
- [Backup and restore](#backup-and-restore)
- [Automatic backups](#automatic-backups), with the [backup before an update](#backup-before-an-update)
- [Temporary files left behind](#temporary-files-left-behind)
- [Service page and shutdown](#service-page-and-shutdown)
- [Logging](#logging)
- [Browser after the start](#browser-after-the-start)
- [Address for displays](#address-for-displays)
- [Desktop tray](#desktop-tray)
- [Packages](#packages)
- [Online docs](#online-docs), with the [link check](#link-check)

## Overview

- Administrators back up the whole data folder into one ZIP file and restore it, by hand or from the backups the service makes on its own. The store's `backup.rs` and `auto_backup.rs` do the work, the server's `backup_api.rs` serves it and `BackupPage.svelte` shows it.
- The service page (`ui/src/ServicePage.svelte`, served by `service_api.rs`) shows how the service runs, checks for a new version when asked (`update_check.rs`) and restarts or stops the service through one graceful shutdown path in `shutdown.rs`.
- The desktop tray (`slotpilot-tray`) starts the service as its child and talks to it over its pipes in the line protocol of `slotpilot-control`.
- The packages are built by the bash scripts in `packaging/`, the same way locally and in CI, and so are the online docs on GitHub Pages.

## Backup and restore

Administrators save everything in one ZIP file and restore it later.

### What a backup holds

`slotpilot-store/src/backup.rs` writes one ZIP with:

- `manifest.json` with format `slotpilot.backup` and version;
- the database, copied with `VACUUM INTO`;
- `tracks/`, `races/`;
- `photos/` (with `cars/`, `slides/` of the slide show, `tracks/` with the logos of the tracks of other installations, `signups/` and the logo for printouts, `print-logo.<ext>`);
- `melodies/` (with `teams/`);
- `extensions/`, without the folders the service works in there (names starting with a dot, see [extensions.md](extensions.md#the-extensions-folder));
- `voices/`.

What the service keeps of each extension package beside its files (whether a layout or plugin is on, whether its plugins are approved, whether an editor made it, `extension_state`; [extensions.md](extensions.md#on-and-off)) is in the database, so it is in every backup, the automatic ones too, and a restore brings it back together with the packages.

It never holds the speech cache, `backups/` or hidden files and folders. The built-in themes come with the program, not from the data folder, so no backup holds them.

The format version stays 1 when a folder is added, as for `melodies/` and `extensions/`: a backup made before restores, and the folder it lacks is removed; an older SlotPilot refuses a backup with the new folder as an unexpected entry (`UnexpectedEntry`).

A backup may leave out the voices (`Content`; the manifest then says `"voices": false`, written only then). Restoring such a backup keeps the voices there are.

`DatabaseCopy` takes the database copy apart from packing, so the database is held only while it is copied (`App::copy_database`). `App::backup_lock` keeps backups and restores apart.

### Restoring

`stage_restore` unpacks into a hidden folder in the data folder and checks everything first:

- manifest and version;
- safe paths;
- entry and size limits;
- the database whole by `PRAGMA quick_check` (`db::quick_check`, read-only, before it is opened: a file damaged past its first page opens all the same), then opens and migrates it;
- at least one usable track and race profile.

It also clears the journal and the firmware update kept (`forget_firmware_update`), so a job from the backup is never taken up. Each file unpacked is synced to the disk, then every folder of the hidden one (`atomic_file::sync_tree`), so that a power cut after the swap never leaves empty files where the old ones were.

`StagedRestore::apply` swaps the items in by renaming and undoes the steps if one fails. Before the first swap it writes the marker `.restoring.json` (`APPLYING_FILE`: the staged and old folders, what is swapped and what the backup has), removed once all is swapped and the data folder synced. `apply_then` also opens something (the database) once all is swapped, while the old items are still kept, and undoes every step the same way if that fails.

`App::restore` (only in setup):

1. writes a safety backup to `<data dir>/backups/`;
2. swaps the open `Database` in the shared mutex for an in-memory one while the files move;
3. opens the restored database (`apply_then`); if it does not open, the data before the restore is put back and opened again, and the restore is refused. Should that fail too, the service ends with an error (`fail`) rather than go on with the empty database in memory, which would keep no results and let anyone create the first administrator; the safety backup holds the data from before;
4. clears the speech cache and reloads profiles, setup choices, the speech settings, the theme chosen per area (a new revision, so every page shows the restored look) and the field;
5. counts laps of a run under way when the backup was made as discarded. The results of a backup from before [the lap log](results.md#the-lap-log) are taken over within seconds, as after an update.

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
|---|---|---|
| `schedule` | `daily`, `weekly` or `off` | `daily` |
| `time` | the local time of day, `HH:MM` | `03:00` |
| `weekday` | the day of a weekly backup | `monday` |
| `after_race` | back up after each race | on |
| `voices` | include the voices | off |
| `target` | `null` for `<data dir>/backups/`, else an absolute path such as a USB stick or a network drive the system has mounted, never made by the service | `null` |
| `keep` | how many to keep, 1–1000 | 10 |

The settings are `checked` before saving.

### State

What the backups did is in the table `auto_backup_state`:

- `since`: the time of the database's making (or of the update that brought the table, before 0.1.0), so a backup planned before is not due at once;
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

The server's `auto_backup.rs` has `check`, called every 30 s (`CHECK_INTERVAL`) from `main.rs`, the first time at the start, so a backup missed while the computer was off follows then. It:

- backs up when one is due and `App::is_live` is false (never while a run runs, is paused or the start lights count down);
- notes it;
- prunes;
- sets the status's `backup` (`App::set_backup_notice`).

A race ended is a `Save` of a race or the overall result of a race in heats (`App::race_ended`). A backup takes the note before it copies the database (`take_race_ended`) and puts it back if it fails, so a race that ends while a backup is written stays noted for the next one.

### Backup before an update

Before a new version brings the database of an older one up to date, it backs up everything. The store's `update_backup.rs` and the server's `auto_backup::before_update` do it; `main.rs` `open_database` calls it after `recover_restore` and before `Database::open`, at the start of the service and of `reset-password`.

- **Whether**: `db::pending_migrations` opens the file as it is (`Database::open_as_it_is`: read-write so a journal left by a crash is rolled back, no migration, no new file) and reads `PRAGMA user_version`. Migrations are pending for a version from `OLDEST_VERSION` (9, 0.1.0) up to the latest. No file, an empty one (version 0), one up to date, one from a newer version (which `open` refuses with `TooNew`) and one from before 0.1.0 (versions 1 to 8, which `open` refuses with `TooOld`, so the start ends with its message and the file stays as it is) need no backup.
- **What**: `write_update_backup` reads the automatic backups' settings from that database (only the `settings` table, which every schema has), takes the `DatabaseCopy` from it with `VACUUM INTO` (no new schema needed) and writes a backup with the voices as `AutoBackupSettings::voices` says, into `AutoBackupSettings::folder` (a `target` that is missing is never made: `TargetMissing`). It is written like an automatic backup (`AutoBackupJob::write_named`), under a hidden `.slotpilot-before-update-*.tmp` name, then `slotpilot-before-update-<UTC time>.zip` (`UPDATE_BACKUP_PREFIX`, `-2`, … within one second).
- **Pruning**: `prune_update_backups` keeps `UPDATE_BACKUPS_KEPT` (3) of them by the rules of `prune_auto_backups` (both use `prune_backups` for their own kind), whatever `keep` says; pruning automatic backups never touches them.
- **Failure**: `before_update` returns the message and `main.rs` ends the service with it (`fail`, so the tray hears it too); the database is unchanged, since nothing has opened it for writing. `--skip-update-backup` (`cli.rs`, for the service and `reset-password`) leaves the backup out with a warning in the log; a database that cannot be read then fails in `Database::open` as before.
- **Restores**: a restore opens and migrates the backup's database in `stage_restore` with `Database::open`, which makes no backup before an update: `App::restore` writes its `before-restore-*` safety backup of the current data instead, and the backup restored is still there.
- **Tests**: `update_backup.rs` (pending, the old database in the backup, folder and voices, numbering, failure, pruning), `tests/installed.rs` (the database of 0.1.0) and the server's `auto_backup.rs` (`before_update`: three kept, failure stops the start, the switch, a database from before 0.1.0).

### API

`backup_api.rs` also serves:

- `GET`/`PUT /api/backup/auto`: the settings, `folder`, `folder_available`, last success and failure, `notice`, and `files`. Invalid settings give `invalid_backup_settings`.
  - `files` are the automatic backups and those before an update (kind `before_update`) in the folder, and the `before-restore-*` and `before-import-*` ones in `backups/` (the latter made before [a data import](data-import.md), before one is taken back and before [the package of a series](series-package.md) is taken over; without the voices).
  - They are put in order by `order_backup_files` as pruning keeps them: newest first by name, but those named later than both the last backup that worked and the clock now (by a clock once ahead) after all others.
  - Those are marked `named_later`, which the page shows as a warning.
- `POST /api/backup/auto/run`: back up at once (`not_in_setup` while live).
- `GET /api/backup/files/{name}` and `POST /api/backup/files/{name}/restore`: only names of the service's own backups (`unknown_backup`).

### UI

The backup page shows it, with the logic in `ui/src/lib/backup.ts`. Its tabs (`BACKUP_TABS`):

1. **Automatic backups**, shown first, with their status and **Back up now**;
2. **Back up**: by hand;
3. **Restore**: from an upload or one of the service's own files.

Race control shows the status's `backup` as a notice with a link to the page for administrators.

## Temporary files left behind

Files the service writes whole go through `AtomicFile` (the store's `atomic_file.rs`): a hidden file `<prefix><6 random characters>.tmp` in the same folder, then a rename. For most files the prefix is `.<file name>.`. A crash or a power cut in between leaves the hidden file. No backup holds it and no reader minds it, but it takes room.

At the start `temporary_files::clear` (the server's `temporary_files.rs`, with the store's) removes them. It deletes in a user's data folder, so it takes only what the service itself made:

- a regular file, never a link or a folder;
- only in the folders the service writes to, each looked through by itself (nothing recursive), and never in one reached by a link in the data folder;
- a name of exactly that shape, for a file that belongs in that very folder: `.7.png.aB3dE6.tmp` in `photos/`, but neither `.holiday.png.aB3dE6.tmp` there nor `.7.png.aB3dE6.tmp` in `tracks/`. What makes the files says which names those are (`PhotoOwner::is_photo_key`, `remove_temporary` of `Photos`, `Melodies`, `ProfileDir`, `Extensions` and `voice_install.rs`);
- not written to for a day (`LEFT_FOR`). Nothing keeps a second service on another port out of the same data folder, and it may be writing one. So a file left by a crash goes at the first start a day or more later.

| Folder | Temporary files for |
|---|---|
| the data folder | the marker of a restore, the list of announcements prepared ahead |
| `tracks/`, `races/` | profiles, track logos |
| `photos/` with `cars/`, `slides/`, `signups/`, `tracks/` | photos, the logo for printouts |
| `melodies/` with `teams/` | melodies |
| `extensions/` | the marker of a package being replaced |
| `voices/` and its folders per language | uploads and downloads |
| `backups/` | backups of every kind |

It runs after everything that completes what was cut off (a [restore](#recovering-an-interrupted-restore), the files of a [series package](series-package.md#taking-it-over), the replace of an [extension](extensions.md#the-extensions-folder)), and none of these needs such a file. The log says how many went (info); one that cannot be removed is a warning, and the start goes on.

Not its business: the hidden folders, which what makes them clears itself (`backup::remove_left_behind` and its callers), the uploads' folders (`Uploads::new`), the speech cache, and backups in a folder outside the data folder, where pruning removes [half-written ones](#files-and-pruning).

A new kind of file written through `AtomicFile` in the data folder needs its place here, in `remove_temporary_files` or `clear`.

## Service page and shutdown

The service page (`/service`) lets administrators see how the service runs, read its last log lines, and restart or stop it. It is in **Admin** → **System** (`manage_service` in `permissions.ts`; `ui/src/ServicePage.svelte`, logic in `ui/src/lib/servicePage.ts`).

### Log buffer

`logging.rs` keeps the last `LOG_LINES` (200) lines the console filter lets through in a `LogBuffer`: a layer of its own, without colours, numbered by `seq`.

### API

`service_api.rs` (tag `service`, experimental, administrators, also by API token) serves:

- `GET /api/service`: `ServiceStatus` with version, commit, `started_at`, `uptime_s`, `address`, `data_dir`, `log_dir`, `os`, `arch`, `memory_bytes` (from `memory-stats`, or null), `busy` (= not `App::in_setup`) and `supervised`;
- `GET /api/service/log` and `log.txt` (download);
- `GET /api/service/diagnostics`: the [diagnostics package](#diagnostics-package);
- `POST /api/service/update-check`: `UpdateCheck` (see [The check for a new version](#the-check-for-a-new-version));
- `POST /api/service/restart` and `/stop`: 202, then the shutdown; `shutting_down` 409 once one was asked for.

### The check for a new version

`update_check.rs` (`UpdateChecker`) asks GitHub for the releases, only when `POST /api/service/update-check` is called; a POST, so that `same_origin_only` keeps pages of other sites from causing it.

- **The request**: one `GET` of `RELEASES_URL` (fixed, the newest 100 releases) with ureq and the TLS settings it shares with the voices (`https.rs`); `Accept` and the `User-Agent` `SlotPilot` are its only headers besides `Host`. Https only, no redirects, 20 s in all, at most 16 MiB. A proxy of the environment is used, as for the voices.
- **Which versions**: drafts, releases marked as pre-releases and every tag that is not exactly `v<major>.<minor>.<patch>` are dropped; the rest count if they are newer than the version running by SemVer, so a release candidate is offered its finished version. A development build counts as the version in `Cargo.toml`.
- **Links** must be exactly those of the repository's releases: a package with another address is not offered, and a release with its page elsewhere makes the answer unreadable rather than "up to date".
- **The package**: `installation` finds out how the program was installed, once at the start, from its place and the files beside it:

  | Found | Installation |
  |---|---|
  | `unins000.exe` beside the program (Windows) | `windows_setup` |
  | the program lies below `APPDIR` | `app_image` |
  | `/usr/bin` and dpkg's list of the package `slotpilot`, or of `slotpilot-desktop` too | `deb`, `deb_desktop` |
  | `/usr/bin` and `/usr/share/licenses/slotpilot` | `arch` (built from the source: no package) |
  | `LICENSE`, `README.md`, `third-party` and the tray beside the program | `archive` |
  | anything else | `null`: every package for the system is offered |

  `package_names` has the names of the files; it follows the scripts in `packaging/`, so change both together.
- **Failures**: `updates_unreachable`, `updates_refused` (403 and 429, the rate limit) and `updates_unreadable`; the log has the details.
- **Kept**: an answer for 10 minutes in memory, a failure not at all. Clicks during a request wait for its answer.

`UpdateCheck.svelte` shows the button beside the version and `UpdateResult.svelte` what was found. The release notes are Markdown from the internet: `releaseNotes.ts` reads them into data and `ReleaseNotes.svelte` shows them as elements, never through `{@html}`; HTML stays text, and only https links become links.

The tests run against a server of their own (`FakeGithub`). To try the page by hand, a debug build asks the address in `SLOTPILOT_DEV_RELEASES_URL` instead of GitHub (plain HTTP too), e.g. a file served by `python3 -m http.server`; release builds do not know the variable.

### Shutdown

`shutdown.rs` has one graceful path for the page, **Ctrl** + **C**, `SIGTERM` and `SIGHUP`:

- `Shutdown` is a watch the server waits on with `with_graceful_shutdown`, at most `SHUTDOWN_WAIT` 5 s (in `main.rs`). Then `Links::stop` ends every connection thread, each closing its controller, an OSRP device with `BYE`.
- `serve` builds the runtime itself, so that it waits for jobs still running on threads for blocking work at most `BLOCKING_WAIT` 3 s (`shutdown_timeout`; `#[tokio::main]` would wait for them without end). Such a job is mostly a backup being written, automatic or asked for, to a slow USB stick or network drive: it ends unfinished with the process, a warning in the log says so, and its half-written file stays hidden (a name starting with a dot) and is never taken for a backup; one of an automatic backup is removed a day later. All three waits together (at most 13 s) stay within the 15 s the tray gives a stop before it ends the service.
- `plan` decides how the process ends:
  - stop: 0;
  - restart: `EXIT_RESTART` 75 with `SLOTPILOT_SUPERVISED=1`, else `exec` of `current_exe` with the same arguments on Unix, else a new copy on Windows.
- `perform` does it after the listener is dropped.
- `bind_retrying` waits up to 5 s for a taken address.

### Keeping the computer awake

While the service is not in setup (`busy`), `keep_awake.rs` (`KeepAwake`, a thread of its own, from the same watcher that tells the tray `busy`) keeps the computer from sleeping:

- Linux: logind's idle and sleep inhibitor, else idle only, asked for through zbus. logind keeps a lock until the file it gave for it is closed, so the connection to the bus is closed at once. `logind_keeps_the_locks_while_they_are_held` (`--ignored`) tries it with the real logind;
- Windows: `SetThreadExecutionState`, through the `keepawake` crate;
- macOS: a power assertion, through the same crate.

A refusal is logged once and changes nothing else.

### UI

The page confirms each action with `confirmDialog` (stronger while `busy`), then follows the service (`nextPhase`):

- restarting until it answers with another `started_at`;
- stopping until it no longer answers, then stopped (`pollInterval`, `restartOverdue`).

The log box (`.log-box`) and `button.danger` are global in `app.css`.

## Logging

The handbook's [Logs](../user/src/operations/logs.md) page says what users see; this is how it is built.

### Console and log files

The console log uses `tracing`, set up in the server's `logging.rs`:

- Without options it shows warnings and errors. More with each option (`filter`: SlotPilot's own crates one level more than the libraries):

  | Option | Adds |
  |---|---|
  | `-v` | what happens |
  | `-vv` | details such as every track event |
  | `-vvv` | everything, also from libraries |

- `RUST_LOG` (a target list such as `slotpilot_server=debug,warn`) overrides it (`choose`); one that cannot be read is ignored with a warning.
- `--log-dir <folder>` also logs to a file per day (`tracing-appender`, `slotpilot.<date>.log`, 30 kept, `KEEP_FILES`).
  - The files have their own filter: `--log-level` (a level or a target list), by default everything of SlotPilot and info of the libraries (`file_filter`).
  - The files can be switched on and off while the service runs (`FileLog`; see [Logs](#logs) of the tray).

`slotpilot-core` does not log, since a recovery replays it; the server logs what it gets back.

`slotpilot-cc-cockpitxp` logs:

- what it found on connecting;
- events the controller lost (on the Due also events whose answer came too late to be used, after the port had been quiet for as long as an answer may take);
- why a connection ended (also kept as `ended()` on both controllers; the service shows it as the detail of a lost connection in race control and in the connector test's log), on the Due also when its clock went back, a restart of the board that the port did not notice, after which the service opens and sets it up again;
- and at trace level the input changes and the outputs set.

### Controller log

`--controller-log <folder>` writes everything said with a track controller to a new text file per start (`controller_log.rs`, `ControllerLog`); the service always prints its path. It holds:

- the bytes, through a `Tap` (from `slotpilot-cc-wiring`) that `hardware_opener` in `connector.rs` puts on each link;
- the connector's `InputEvent`s and the passes relayed from the connection's events;
- the clock samples taken (device time and round trip);
- why the connection ended.

For an OSRP device the values of `SET` are left out (`redact_osrp_sets`), as in the connector test's byte log, so no secret is written down. The values a device tells of its settings are in the bytes; it never tells one of the type `secret`. A `SET` the device does not answer is logged without its value too (`Command::described`).

`hardware_opener` always goes through the `ControllerLog`, which only looks at whether it is on (`is_on`), so it can be switched while devices are connected. Whatever comes before its sinks, such as the redaction, has to see the bytes also while it is off.

## Diagnostics package

`GET /api/service/diagnostics?replace_names=true|false` gives administrators one ZIP for a bug report (`diagnostics_package.rs` and the folder beside it; the handbook's [Diagnostics package](../user/src/operations/logs.md#diagnostics-package) lists its files). The button is in `ServicePage.svelte`; its checkbox is ticked again with every visit and not kept anywhere.

### Making it

- `App::package_facts` gathers what it needs from the session and the database, each lock held only for that and never both. Everything after that holds no lock: it runs with `spawn_blocking`, one package at a time (`packing`).
- It is written to a file without a name in the data folder, so nothing stays behind, and sent from there.
- **Size** (`shorten.rs`): only the end of a large file is read, and what is left of it begins with a whole line under a first line that says so. The log files together and the connector log get 16 MB each before compression; if the ZIP is then above `MAX_BYTES` (24 MB), it is written again with 8 MB each, which fits even if nothing compresses. Everything else gets 1 MB per file. The newest log file is served first.
- A log that is missing, vanishes or cannot be read is noted in `summary.txt` and stops nothing.

### What never gets in

Secrets are left out whatever the checkbox says:

- **Profiles**: `profile_fields.rs` lists the fields that get in, and which of them are texts or addresses. A field it does not list is left out; a test compares the list with the schemas, so a new field needs a decision there. The logo is left out, and so is the `uuid`, which profile files the club gives away have too; the log lines about UUIDs do not name them either.
- **Start options** (`start_options` in `known.rs`): the program's options, the variables `SLOTPILOT_*` and `RUST_LOG`, no other variable; they go through the same scrubbing as the logs.
- **Logs** (`scrub.rs`): the Wi-Fi password and the key of the sign-up, literally as they are in the database; and everything that looks like a token, a password hash, the key of a link, a login in an address, or a value after a word such as `password` or `token`. `<removed>` takes its place.
- **Connector log** (`connector_log.rs`): the bytes are put together per device and direction, since a line may be split between two entries, and the values of `SET` and of settings that are secret by type or name are overwritten with `78` (`x`). The length stays, the checksums no longer fit.

A new log line must not hold a secret in the first place; the scrubbing is only the second line of defence.

### Placeholders

With `replace_names`, one `Scrubber` goes through all files, so the same name or address always has the same placeholder. Drivers, teams and users have their id in the database as the number, the one that the commands in the log show too; so do guests waiting in the sign-up (`Guest 3`). Everything else is numbered as it comes: `ip-1`, `mac-1`, `host-1`, `device-1` (the uid of an OSRP device), `device-name-1` (the name it was given), `id-1`. Loopback addresses and the public hosts SlotPilot itself asks stay.

`names.rs` compares whole words, the longest name first, in any case, also joined (`AnnaMuster`, `anna-muster`), with umlauts spelt out and with a genitive s. A name that may be an ordinary word has a stricter rule:

| Name | Replaced |
|---|---|
| Four letters and more, or several words | everywhere |
| Up to three letters (`Max`) | as it is saved, with any capital letter, or joined with a hyphen (`max-bahn`); `max` alone and `max_laps` stay |
| One character, only digits, or a word of the logs (`LOG_WORDS`: `Start`, `ERR`, `admin`) | only as a text of its own: in quotes, or where the log names a user (`… logged in from`) |

The names of OSRP devices come from the logs, since a device may be gone or renamed: before anything is replaced, `device_names.rs` looks through all logs of the package for the lines that tell one (connected, found, gone, renamed), and `connector_log.rs` through the bytes (`HELLO`'s answer, `NAME`). In these lines a name is always replaced, elsewhere by the rules above, but only as a whole: its single words may be anything. A name that a person has too keeps the person's placeholder. **A new log line with a device's name needs its form in `FORMS`.**

Names of our own profiles (the track profile, its devices and lanes, the race profile), of runs, views and plugins stay, except for the names above within them: the logs name devices and profiles by ids made from them, they are often plain words (`Relays`), and without them nobody could tell which device a line is about.

The time, level and target at the beginning of a log line are never touched. If the logs get a word that a driver may be called, add it to `LOG_WORDS`.

## Browser after the start

Once the service listens, it opens pages in the default browser of its own machine, as administrators chose on the page **Browser settings** in **Admin** → **System** (`ui/src/BrowserSettingsPage.svelte`, `ui/src/lib/browserSettings.ts`), a box to tick for the start page and for each preset:

- a list of targets, the start page and presets by slug, each once and in order (`BrowserStart` and `BrowserTarget` in the store's `settings.rs`); an empty list opens nothing;
- kept as the `browser_start` setting, a JSON list of texts (`["home","preset:tv"]`);
- the start page alone is the default, also when nothing is stored or what is stored cannot be read; a target in the list that cannot be read is left out;
- earlier versions kept one choice as a bare text; reading takes it as the list it stands for (`off` → `[]`, `home` → the start page, `preset:<slug>` → that preset), and the next save writes the list.

The server's `browser.rs`:

- serves `GET` and `PUT /api/settings/browser` (`{open: [{kind: "home"} | {kind: "preset", slug}]}`, administrators only, `unknown_preset` for a preset that does not exist, a target given twice kept once); the page sends the start page first, then the presets in the order of the preset list;
- opens the pages after binding through `slotpilot_control::open` (`xdg-open`, `open`, `rundll32 url.dll,FileProtocolHandler`), on a thread of its own, one every two seconds (`PAUSE_BETWEEN_PAGES`), so the browser the first one started takes the others and an opener that waits for the browser holds up none of them.

The address is `localhost` when the service listens on every address; a preset deleted since is skipped with a warning in the log (`start_urls`).

`--no-browser` (`cli.rs`) skips it. The systemd unit and every test that starts the service pass it (the tray's tests through `Config::args`). The tray itself never does, and opens nothing on its own when it starts the service, only from its menu and when it is started a second time.

## Address for displays

The network settings page (administrators, `ui/src/NetworkSettingsPage.svelte`, `ui/src/lib/networkSettings.ts`) fixes the address phones and displays reach the service at, or leaves it to the service: the default, also when nothing is stored (the store's `display_address` setting, `Database::display_address`).

The server's `display_address.rs` serves:

- `GET /api/display-address`, public (in `PUBLIC_READS`): `{address, source: fixed|automatic, reason: no_network|local_only}`, with a reason only when there is no address;
- `GET` and `PUT /api/settings/display-address`, administrators only: `{fixed}`, `null` for automatic.
  - A fixed address is checked and normalised by `normalize_display_address` with `cors::normalize_origin` (`http://` added when it has no scheme), else `invalid_display_address`.
  - The answer also carries the address that applies now.

Automatic means `slotpilot_control::lan` (`reach`, `choose`): from the address the service really listens on and the machine's interfaces, the route's address first, never virtual, VPN or container interfaces. It is worked out on each request, since the network may change.

How the listening address plays in:

- `SLOTPILOT_ADDR` is parsed as a `SocketAddr` (`place::listen_addr`), so IPv6 works in brackets (`[::]:8080`). The listener is a plain `tokio::net::TcpListener`; nothing sets `IPV6_V6ONLY`, so whether `[::]` also takes IPv4 is the operating system's default.
- A loopback address (`127.0.0.1`, `[::1]`) gives `local_only`; any other single address is taken as it is (`url_of` puts an IPv6 one in brackets).
- An unspecified one (`0.0.0.0` or `[::]`) gives an IPv4 address of an interface only; IPv6 interface addresses are never chosen.

The service announces nothing by mDNS: `mdns-sd` only browses for `_osrp._tcp` (see [controllers.md](controllers.md)); a name such as `slotpilot.local` must come from the network.

The page **Set up a display** (`linkBase` in `ui/src/lib/displayAddress.ts`) puts into every link and QR code:

- the fixed address;
- the automatic one only when the page is open on a loopback host;
- else the page's own origin.

A line says which, or why phones cannot reach it, with a link to the network settings page. Its open buttons stay relative. The tray's menu shows the same address (see [Address for phones](#address-for-phones)).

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
  - stopping (`Stopping`, with `restart` only when it is to be started again, as since 0.1.0; a line without it reads as `restart: false`; `shutdown::stopping`);
  - failed, with a reason.
- Unknown lines are ignored on both sides.

Never write anything else starting with that prefix to standard output, and print through `control::say`, since `println!` panics once the tray is gone.

### Ending and crashes

The end of the service's standard input means the tray is gone, so the service stops gracefully (the server's `control.rs`, at most 15 s, then outputs made safe and exit 1).

The service's own time limit begins only once it reads `stop` or `restart` or its standard input ends. So when the service says it stops or restarts on its own (as from the service page), the tray tells it the same (`stop` or `restart`; its first request counts, so nothing else changes) and its time limit begins too.

The tray kills it after 20 s, also a service that said it stops on its own and then hangs: by then its time limit has made the outputs safe, unless the service is so stuck that even that did not run.

How the tray treats the end of the service:

| The service said | It ends | The tray |
|---|---|---|
| that it stops | without exit code 0 or 75 (killed or failed) | shows it stopped with a notice, never started again |
| that it restarts (`Stopping { restart: true }`, as from the service page) | however it ends | starts it again, not counted as a crash |
| neither | without either code | counts it as a crash and starts it again once, unless it crashed within 10 minutes before |

### Structure

- `machine.rs` (inputs to effects, with the time passed in) and `menu.rs` (state to menu) decide without I/O.
- `runtime.rs` runs them with `child.rs` and the `Desktop` trait:
  - `desktop_linux.rs`: ksni, kdialog or zenity, notifications and logind through zbus, no GTK; a question in a notification left unanswered for 2 min counts as "no" and the notification is closed, so one the notification service lost does not keep the tray from asking again; the login session's state is looked at every 5 s (`quit_at_logout`), and after a failure of the system bus again 30 s later;
  - `desktop_native.rs`: tray-icon, tao's event loop on the main thread, rfd.
- Its tests run the real service if it is built.

### Address for phones

The menu's address for phones is the service's `DisplayAddress` while its own service runs, else worked out with `lan::reach` (`phone_reach` in `runtime.rs`): a service of another start, or one too old to tell.

### Other starts and autostart

- A service of another start is found by asking `GET /api/about` (`probe.rs`) and left alone.
- `instance.rs` keeps one tray per data folder (`<data dir>/tray/`) and takes the wishes of other starts (open, `--quit`). A `--quit` while another question is open (whether to restart during a run) is not asked (`Effect::Declined`) and answered at once that the tray goes on; while the question whether to quit is open, it waits for that answer.
- `autostart.rs` writes:
  - on Linux, an XDG autostart entry (`slotpilot-tray.desktop`, with `$APPIMAGE` as the program in an AppImage);
  - on macOS, a launch agent (`io.github.element54.slotpilot.plist`);
  - on Windows, the registry's `Run` key (`SlotPilot`).

### Texts

Its texts are in `text.rs` in German and English by system language, worded as the UI's; keep them in step. The texts call the controller log "connector log".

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

`build.sh <target>` runs after the UI and the handbook are built. It stops if `ui/dist/index.html` or `docs/user/book/index.html` is missing, where a release build only warns.

It builds the service and the tray and collects what every package carries (programs, licence, README, third-party notices) in `dist/stage/<target>/`. It does so with `SLOTPILOT_REQUIRE_LICENSES=1`, so the server's build script fails instead of warning when it cannot list the crates' licences.

From that folder these scripts make their packages:

- `archive.sh`
- `debian/build.sh`
- `appimage/build.sh`
- `windows/build.sh`
- `macos/build.sh`, by hand on a Mac only: neither CI nor the releases build anything for macOS (GitHub often cancels macOS jobs for want of a runner); the handbook's [macOS page](../user/src/operations/installation/macos.md) walks people through it.

A new notice goes into `build.sh` only.

Helpers:

- `version.sh` words the version for each package: a development version sorts between the release before it and the one it leads to (e.g. `0.1.1-dev.<time>.<commit>` after 0.1.0); see [releasing.md](releasing.md#pre-releases-and-development-versions).
- `fetch.sh` downloads tools with a fixed version and checksum only (Inno Setup, the AppImage runtime).

Linux programs are built on Ubuntu 22.04 for its glibc.

### mdBook

The handbook is built with mdBook 0.5.4:

- in the workflows, installed by `taiki-e/install-action` (the release archive, checked by the SHA-256 in the action's manifest);
- in the PKGBUILD, Arch's `mdbook` (a make dependency).

`check-mdbook.sh` stops when `mdbook --version` is another version than the entry `mdbook` in `crates/slotpilot-server/third-party/mdbook/packages.json`, whose licences the packages carry. It runs:

- in the workflows after installing mdBook;
- in the PKGBUILD before building the book;
- in `build.sh` whenever an `mdbook` is on the path.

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

The Windows installer (Inno Setup, `windows/slotpilot.iss`) installs for the current user without administrator rights (`PrivilegesRequired=lowest`), so `{autopf}` is `%LOCALAPPDATA%\Programs` and the programs go to `%LOCALAPPDATA%\Programs\SlotPilot`; the data folder is `%APPDATA%\SlotPilot` (`place::data_dir`). It writes autostart exactly as `autostart.rs` does; keep the two in step, as the bundle identifier in `macos/Info.plist` with the launch agent's label.

### Tests

The tests are in `packaging/test/`; read their heads before running them:

- `deb.sh`;
- `arch.sh` in a container;
- `systemd.sh`;
- `windows.ps1` on throwaway machines only;
- `appimage.sh`, `macos.sh` (by hand on a Mac; not in CI) and `archive.sh` with scratch folders;
- `version.sh`, which tries `packaging/version.sh` in throwaway repositories;
- `smoke.sh`, which several of them call, checks the built-in UI and handbook.

With Wine, always set `WINEDLLOVERRIDES=winemenubuilder.exe=d`, else it writes menu entries into the real home folder.

## Online docs

The handbook and the API reference are also online on GitHub Pages, https://element54.github.io/slotpilot/, served from the branch `gh-pages`. Each version has a folder of its own:

| Folder | What | Updated |
|---|---|---|
| `dev/` | the development version, of `main` | on every push to `main` |
| `v<major>.<minor>/` | a release, e.g. `v0.2/` | by each release of that minor version |
| `latest/` | the newest release | by each release that is not older than the one there and not a pre-release |

The root (`index.html`) leads to `latest/`, or to `dev/` while there is no release.

### What a folder holds

- The handbook, built with mdBook with the folder as its `site-url` (`/slotpilot/dev/`, …), so `404.html` works at any depth.
- The files in `docs/user/online/`:
  - `online.css` in every folder: shows what is marked `online-only` (hidden elsewhere), such as the link from the API page to `api/`, which does not exist in the service. The link is still in the service's HTML, hidden, so the link check of that build leaves out `api/index.html` (see [Link check](#link-check));
  - `dev-notice.js` in `dev/` only: a notice at the top of every page that this is the development version, with a link to the same page in `latest/` once there is a release.

  They are added only to these builds by setting `additional-css` and `additional-js` through mdBook's environment variables, never in `book.toml`, so the handbook in the service has none of them. The variables replace the lists of `book.toml`, so `additional-css` there names `book.toml`'s own `css/gallery.css` (the picture grids) as well.
- `api/`: Swagger UI with that commit's `schemas/openapi.json`, set up as the service's `/api/docs` (`swagger-initializer.js` in `docs/user/online/`).
  - Its files come from the same archive the service embeds them from (in `crates/slotpilot-server/third-party/swagger-ui/`).
  - They come with its licence, its notice and the notices in `crates/slotpilot-server/third-party/swagger-ui/`, which must be of the same version.
- `version.txt` (releases only): the version, which decides whether a release may replace `latest/`.

### The script

`packaging/pages.sh` does all of it, the same locally and in CI:

- `build <dev|vX.Y.Z> <out-dir>` builds the folders to publish: `dev/`, or `vX.Y/` and (unless a pre-release) `latest/`.
- `install <out-dir> <site-dir>` puts them into a copy of the files of `gh-pages`, each replacing the one there, and writes the root's `index.html`, `404.html` (that of the folder the root leads to) and `.nojekyll`.
- `publish <out-dir> <message>` does the same on the `gh-pages` of the remote and pushes the result as the branch's only commit, so the branch does not grow with every push to `main`.
  - It pushes only over the commit it started from (`--force-with-lease`) and tries again when another run published meanwhile, so no folder is lost.

`PAGES_BASE` sets the path the site is served at (default `/slotpilot/`). To look at it locally, build and install into a folder named like that and serve its parent:

```sh
packaging/pages.sh build dev /tmp/pages/out
packaging/pages.sh install /tmp/pages/out /tmp/pages/site/slotpilot
python3 -m http.server -d /tmp/pages/site   # http://localhost:8000/slotpilot/
```

### The workflow

`.github/workflows/pages.yml` runs on every push to `main` and is called by `release.yml` after the release is published, so the docs of a version go out only with it.

- A build job builds the folders and checks their links and anchors with lychee (offline, with `lychee.toml`, its root the built site).
- A publish job, the only one allowed to push, publishes them.
- A newer push to `main` cancels the run of an older one; a release's run is never cancelled.

### Link check

CI checks the links and anchors between the docs with [lychee](https://lychee.cli.rs) 0.25, offline, in the handbook job of `ci.yml` after `mdbook build docs/user`. Links to other sites are not followed, since they break without a change here. From the repository root, after building the handbook:

```sh
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'
```

That checks the Markdown files at the root and in `docs/` (the handbook's sources too) and the built handbook's HTML; `osrp/`, `ui/`, `target/` and `dist/` are left out. The book's CSS is not checked: lychee takes its `data:` URIs for links.

The options are in `lychee.toml` at the root, which lychee reads from the folder it runs in, so CI and a local run are the same; `pages.yml` uses it too and replaces only its root folder with that of the built site. It:

- resolves root-relative links in the built handbook, where `/docs/` is the book itself, as the service serves it; only `404.html` has one (`<base href="/docs/">`);
- leaves out only the link from the API page to `api/index.html`, in the sources and the book, which only the online docs have.
