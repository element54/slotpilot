# Architecture

The overall design of SlotPilot: what it is built with, its crates, the constraints every change has to respect, how the race core, the connectors and the server work together, and how the service serves the UI and the handbook. The code lives in the workspace crates in `crates/` (see [Crates](#crates)); the server's files named here are in `crates/slotpilot-server/src/`, the browser UI is in `ui/`.

Sections:

- [Overview](#overview)
- [Decided architecture](#decided-architecture): technology, crates, the OSRP connector
- [Constraints that shape the code](#constraints-that-shape-the-code)
- [Core types and the WebSocket protocol](#core-types-and-the-websocket-protocol)
- [Connections](#connections)
- [The session and live messages](#the-session-and-live-messages)
- [Who gave a command](#who-gave-a-command)
- [Setup choices](#setup-choices)
- [Crash recovery](#crash-recovery)
- [Latency](#latency)
- [Chaos](#chaos)
- [Serving the UI and the handbook](#serving-the-ui-and-the-handbook)

## Overview

SlotPilot is one local Rust service on the machine wired to the track; it serves its own TypeScript/Svelte browser UI and sends it live data over WebSocket.

- The race logic lives in `slotpilot-core`, which has no hardware, network or I/O code.
- Connectors (the `slotpilot-cc-*` crates) turn the track's hardware into track events stamped with the controller clock.
- `slotpilot-store` keeps profiles as JSON files, extension packages as folders, and everything else in SQLite.
- `slotpilot-server` ties them together.

In the server, the session (`session/`) holds the race and takes the connection's events and race control's commands. `app/` broadcasts the race to every client and journals it, so a run survives a crash of the service.

## Decided architecture

### Technology

- The service is written in Rust.
- The browser UI is TypeScript with Svelte and Vite, built as static files that the Rust service serves itself, and gets live data over WebSocket.
- The service is a single local binary on the machine wired to the track controller; any number of browsers on the LAN connect to it. There is no cloud.

### Crates

The workspace crates (`members = ["crates/*"]` in the root `Cargo.toml`):

| Crate | Role | Depends on |
|---|---|---|
| `slotpilot-core` | Race logic: modes, laps, times, fuel, qualifying, scoring. No hardware or network code | – |
| `slotpilot-cc` | Circuit Connector: common trait for all track controllers (read events, switch outputs) | core |
| `slotpilot-cc-sim` | Simulator connector: passes triggered by race control's keys (or `POST /api/commands`) | cc |
| `slotpilot-cc-cockpitxp` | Connectors for Cockpit-XP controllers with their original firmware: `due` (Arduino Due over USB serial) and `usbbox` (the USB box over USB, through `nusb`) | cc, cc-wiring |
| `slotpilot-cc-wiring` | What the wired connectors share (listed below the table) | cc |
| `slotpilot-cc-osrp` | Connector for devices that speak OSRP (Open Slot Racing Protocol, spec in the `osrp/` submodule, as of its commit `94d7838`) on a serial port, over TCP or over Bluetooth LE; described in [The OSRP connector](#the-osrp-connector) below | cc, cc-wiring |
| `slotpilot-cc-rpigpio` | Connector for the GPIO pins of the Raspberry Pi the service runs on (details below the table) | cc, cc-wiring |
| `slotpilot-cc-adalight` | Connector for LED start lights over Adalight on a serial port (details below the table) | cc, cc-wiring |
| `slotpilot-cc-carrera-cu` | Connectors for the Carrera Digital 124/132 Control Unit on its serial cable or over Bluetooth LE (details below the table) | cc, cc-wiring |
| `slotpilot-cc-bepfe` | Connector for the Bepfe-Impulselektronik, a serial box with a light sensor and a power relay per lane (details below the table) | cc, cc-wiring |
| `slotpilot-store` | Track and race profiles as JSON files; SQLite for drivers, cars, users, races, laps, presets; JSON (versioned, with JSON Schema) and CSV export; extension packages and the built-in themes | core, import |
| `slotpilot-import` | Reads the data of other race programs into one neutral model; knows neither the server nor the store ([data-import.md](data-import.md)) | – |
| `slotpilot-server` | axum/tokio web server, auth and roles, WebSocket live data, offline generation of announcements, presets, race orchestration | core, cc, cc-wiring, cc-sim, cc-cockpitxp, cc-osrp, cc-rpigpio, cc-adalight, cc-carrera-cu, cc-bepfe, store, import, control |
| `slotpilot-control` | What the service and the program that starts it agree on: the control channel's lines, environment variables and exit code, the default address and data folder, opening the browser and folders | – |
| `slotpilot-tray` | Desktop tray program that starts, shows and ends the service; the service itself stays free of GUI dependencies | control |

The browser UI is not a crate: it is the pnpm app in `ui/`, which talks to the server over HTTP and the WebSocket. All crates live in this repo. The simulator must keep the whole system usable without any track hardware.

`slotpilot-cc-wiring` holds what the wired connectors share:

- the wiring config (`WiringConfig`: which inputs and outputs belong to which lane);
- the tracker that turns input changes into passes and other `InputEvent`s and those into track events;
- the controller clock;
- the byte tap (`Tap`);
- why a connection ended (`Ended`);
- serial ports (`serial`: one `open` for both serial connectors, the ports listed with USB ones told apart).

`slotpilot-cc-rpigpio`, the connector for the Raspberry Pi's own pins:

- It goes through the Linux GPIO character device (uAPI v2, crate `gpiocdev`), the header's chip found by its label (`pinctrl-bcm2835`, `pinctrl-bcm2711`, `pinctrl-rp1`).
- Edges come with the kernel's time (CLOCK_MONOTONIC, also its `now()`); lost ones are noticed by their sequence numbers and the inputs read again.
- It is part of every build, but opening says `NotAvailable` on other machines and systems.
- The hardware is behind the trait `Header`, faked by `fake::FakePi` (feature `fake`).

`slotpilot-cc-adalight`, the connector for LED start lights:

- `picture`: the frame, colours, brightness.
- Only `set_lights`, no inputs and no clock.
- A thread of its own sends the newest picture, at least once a second, and a dark one on closing.
- `wled` moves WLED to a faster rate with its serial commands.
- `fake` feature for tests (`FakePort`).

`slotpilot-cc-carrera-cu` speaks one protocol over two transports: serial (USB-TTL cable, track profile `carrera_cu_serial`) or Bluetooth LE (AppConnect, `carrera_cu_ble`), polled in lock-step on a thread of its own. Each car id 1 to 6 is a lane; the Control Unit is always the main device, reports passes with its own timestamps, runs its own start lights (pressed by the service through its start key) and keeps the fuel; see [Carrera Digital Control Unit](controllers.md#carrera-digital-control-unit).

`slotpilot-cc-bepfe` runs a Bepfe-Impulselektronik on an RS-232 port with a thread of its own: lap times from the box, a relay per lane, a start light at the box's own connectors. It is written and tested against a fake only, not yet tried on a real box; see [Bepfe-Impulselektronik](controllers.md#bepfe-impulselektronik).

### The OSRP connector

`slotpilot-cc-osrp` talks to devices that speak OSRP. It uses the wiring config, tracker and clock of `slotpilot-cc-wiring`.

#### Transports

- A serial port.
- TCP (`net`); `discovery` finds devices by mDNS (`_osrp._tcp`, through `mdns-sd`).
- Bluetooth LE (`ble`):
  - `BleStream` joins notifications, cuts writes into pieces of ATT_MTU − 3 bytes and subscribes before writing.
  - `Bluetooth` finds a device only by its uid, looking in this order:
    1. the peripheral that had it last (kept in memory);
    2. then those the system knows;
    3. and, if `set_scan_allowed` says so, a scan for the service, taking only those whose scan response carries the uid (service data, AD type `0x21`, `uid_from_service_data`).

    The uid is checked again in the answer to `HELLO`.
  - It lists devices nearby without connecting to any (`nearby`). One scan runs at a time, apart from the connection attempts, of which one runs at a time to each peripheral, so neither a scan for the list nor reaching another peripheral holds back reaching a remembered peripheral within `resume_within`. Reaching the remembered peripheral again (`Search::Remembered`, after a break) gives up after 4 s, all steps together (`again_within`), so a second attempt fits within `resume_within`. How a device is known is a `Reached`:
    - `InUse`: this service is connected to it now (with its uid if known); this comes before the others;
    - `Advertised`: its scan response carries the uid;
    - `Remembered`: its scan response carries none, but this process reached the peripheral before and kept the uid it answered with;
    - `Unidentified`: the rest; it cannot be told apart and is not connected to to find out.
  - The radio is behind the traits `Central` and `Link`, implemented:
    - with `btleplug` in `ble::btle` on a tokio runtime of its own thread (`osrp-ble`), with `libdbus` vendored on Linux through the `dbus` dependency's `vendored` feature so no system package is needed;
    - and by `fake::FakeAir`/`FakeBle` for tests, whose notifications are cut at changing places.
  - The service never pairs; the operating system does.

#### Lines and messages

Lines carry a CRC (`line`): lines from the device must carry an upper-case checksum, and unsigned ones are dropped. `message` reads and writes the commands and what the device sends.

#### The host (`host.rs`)

`host.rs` is the host's side as a state machine without I/O (`Host`, `Mode::Race` with a `Planner` or `Mode::Manage`). Fed with `connected`, `receive`, `poll`, `disconnected` and the time, it gives `Note`s and lines to send.

- **Greeting.** `HELLO` goes out without a uid. The uid answered is checked against the one expected (a wrong device is left without `BYE`, `Failure::WrongDevice`). A `HELLO` answer with `session=` means an older firmware (`OldFirmware`).
- **Configuration.** It is worked out from the device's pins and the wiring (`cfg::plan`):
  - inputs with their debounce, `chaos=` for chaos inputs at their active level;
  - outputs with `off=` from the level that powers nothing;
  - lamps `chaos=0`.

  `Setup::id` is `sp-` and the first 16 hex digits of the SHA-256 of its lines (`cfg::is_ours`). It is sent with `CFG BEGIN`/`IN`/`OUT`/`END id=` only when the device's `cfg` differs.
- **Start.** Then every output is switched off with `OUT`, followed by `START` (`OK first=`). Events (`A` acknowledged, `IN`, `LOST`, `KEPT`) are taken in up to `HELLO`'s `last` before it is ready; the levels are read again with `IO` after `LOST`. An event of a known kind that cannot be read (a fault of the device) is taken in and acknowledged too, reported as one event lost (`EventsLost`), and the levels are read again as after `LOST`. An `OUT` away from off goes out only once those are in.
- **Commands.** One command at a time; its answer is due within 1 s or a `WAIT`, and it is given up after 3 s without a line (`HostTiming::response`), never sent again. After a lost answer the host sends `HELLO` again.
- **Silence and clock.** The connection is broken after 3 s without a valid line (`silence`). Ticks (`T`) are taken as the device clock, and a `PING` goes out at least every second for clock samples.
- **Outputs.** The outputs wanted are kept apart from those known; the latter are dropped when a chaos input fires (an `OUT` refused with `chaos` is tried again after `chaos_retry`).

#### The device thread (`device.rs`)

`device.rs` runs the host on a byte stream on a thread of its own.

- `start` is for a race. Its tracker takes its first sample only at the first device time a tick, event or answer brings, so levels read with `IO` before it wait for it and never anchor the race clock at 0.
- `manage` is for managing a device: no configuration, no `START`, no `OUT`.
- `Options`: the uid expected, `Reopen` to reach the device again, `Timing`, the `Transport`.
- These events are never passed on:
  - those up to the `last` of its first `HELLO` (buffered before it started, e.g. while the service was away with its configuration still in force; a crash recovery pauses the run at its last known time, so such passes could not count anyway);
  - those up to the `last` of the `HELLO` before it configures the device.
- After a break it reaches the device again within `Timing::resume_within` and greets it without `BYE`. The device keeps its configuration and outputs, and the events of the break are passed on, so the race goes on.
  - No attempt outlasts that time: `Reopen` is given its end, so a device out of reach is lost 13 s after its last line (3 s of `silence`, 10 s of `resume_within`). Over the network the last address is tried first, then the name or uid is looked up again.
  - A device that takes the connection but does not answer ends it as well: one opened at the last moment gets `LAST_ANSWER` 0.5 s for its first line, and setting it up may take `Timing::startup`.
  - `OsrpController::interruption` reports the break meanwhile ([Interrupted connections](controllers.md#interrupted-connections)).
- A new `boot` ends the connection as lost. Events the device lost (`LOST`) do not: they are reported as `EventsLost`, and the host reads the levels again with `IO`. When managing, a new `boot` only starts the device time seen anew, so `now()` follows the device's new clock.
- `close` says `BYE` (outputs off) only while this host's configuration is in force (when managing, also while none is), never over another's, and waits for the answer.
- `found_cfg` is the configuration the device had when first greeted, if not this host's.

#### Managing a device

- `OsrpController::request` (`request_guarded` asks a `Guard` right before sending) serves the page's commands.
- `settings` reads what a device with the capability `settings` describes (`settings::Setting`: bool, int, enum, set, text, secret, unknown ones shown only).
- `change_settings` checks several and sends one `SET` each over any transport, setting those changed back when the device refuses one.
- `set_name` sends `NAME`.
- `restart` sends `RESTART` (refused `busy` while a configuration is in force).
- `update` sends an image over a serial link only (`SettingsError::NotSerial`):
  1. `UPDATE BEGIN` with size and SHA-256;
  2. the blocks one at a time in the size the device asks;
  3. `END`;
  4. `APPLY` (`ApplyUnanswered` when its answer is lost).

  After that the device runs it on trial until `KEPT` (`kept`, `restarts`, `is_ready`).

#### Tests

The `fake` feature is for tests (`fake::FakeDevice`, `FakeState`). It covers:

- one active connection, the newest valid `HELLO` winning;
- a configuration kept across connections;
- buffered events with `LOST`;
- ticks (held back with `no_ticks`);
- chaos inputs switching outputs off;
- `BYE`;
- `RESTART` refused `busy` with a configuration in force;
- settings and names;
- updates over serial only, with a trial kept after `keep_after` of a good connection (`crash` falls back);
- an older firmware (`old_firmware`).

## Constraints that shape the code

### Timing comes from the controller

Lap times use the hardware timestamps (1 ms resolution), never host or browser clocks. Debounce each lane with a minimum lap time. Chaos inputs are debounced per kind of hardware:

| Hardware | Chaos debounce |
|---|---|
| Chaos buttons and switches of the Cockpit-XP controllers, which report every edge of a bouncing contact | count once they held their level for 30 ms (`Tracker::settle_chaos`, `CHAOS_SETTLE`) |
| OSRP devices | debounce themselves |
| The connector for the Raspberry Pi's own pins | debounces as they do (sensors 0.5 ms, chaos 20 ms, at the time of the first edge) |

### Fully offline

The service serves the UI and its fonts itself; no CDNs and no web fonts from other sites.

Speech output uses local TTS (Piper or eSpeak NG); Piper voices may be downloaded once, when an administrator asks. The one exception is the browser's own speech, which may use online voices. It is an entry of the [speech table](ui.md#speech-table), the last one unless administrators move it, switch it off or delete it.

### Audio plays only in the browser, per display

There is no audio output on the service machine; the central display (e.g. TV) has its own speaker.

- The server synthesizes announcements (offline TTS) and serves them as audio files.
- Who speaks is a table of entries in order of preference, the same for every display: Piper, eSpeak NG or the browser. The display goes through it, as only it knows whether its browser speaks, and asks the service for one entry at a time. If an entry has no voice, fails or takes too long, the display takes the next one.
- The service keeps the time an entry has, counts its failures for all displays together and caches what was spoken. Its engines share one interface, `SpeechEngine` ([Adding a speech engine](ui.md#adding-a-speech-engine)).
- Each display plays only the events for its selected lanes plus general race events.
- Browsers block audio until a user gesture, so each display needs an explicit "sound on" step.

Administrators install Piper voices, several per language if they like. An entry of the table names one of them for its language, or takes the first one installed. Keep the voice a parameter (in TTS calls and the audio cache key) rather than hard-coding it.

### Race views are a view plus a lane selection

A display is set up by choosing a view (a design built in, a layout or a plugin's view), then its lanes (**Set up a display**, [ui.md](ui.md#view-chooser)).

Views with lanes must therefore render any subset of 1–16 lanes (more than 8 get denser grids: `gridColumns`, `cockpitGrid`, `laneColumns`, `panelColumns`, `denseRows` in `ui/src/lib/views/layout.ts` and `cockpit.ts`).

The combination (lanes, view, colour scheme, display theme, language, sound settings) can be saved as a server-side preset, opened by link or QR code, e.g. a "TV" preset with all lanes. A preset marked **Show in menu** is listed in the side menu under **Displays** ([ui.md](ui.md#presets-in-the-menu)), and the browser settings can open presets at the start ([operations.md](operations.md#browser-after-the-start)).

### Multilingual UI

German and English from the start, more languages addable without code changes. No hard-coded UI strings; all text goes through translation files. The language is chosen per browser/display, and announcements are synthesized in the display's language.

### Colour schemes and themes

Every page must work in both colour schemes (light and dark) and with any theme: use only the design values ([extensions.md](extensions.md#design-values)), never fixed colours. A race view's colour scheme (`mode`), its own display theme (`theme`) and its language are part of a preset.

### Track profile vs race profile

Settings are split in two saved profiles:

- A **track profile** holds everything about the track: lanes, minimum lap time per lane, grid position, hardware.
- A **race profile** holds everything that defines a race but not the track: lap or time race, laps or duration, finish rule, fuel, penalties, qualifying.

Several race profiles exist side by side (e.g. short and long lap race); a race is created from one track profile and one race profile.

Profiles are stored as JSON files, one per profile, versioned and with a JSON Schema, so they can be shared; everything else is in SQLite. In `slotpilot-core` they map to `TrackSettings` and `RaceRules`.

Writes to SQLite that must happen all together or not at all go through `Database::atomically`: a savepoint, a transaction of its own or a part of one begun already, so such writes nest (the journal, deleting a driver, deciding a sign-up, teams, presets, the import of drivers and cars, the series import, planning race evenings and beginning one). Only the migrations and the writes of users and logins, which take the database `&mut` and so never run inside one, begin transactions of their own.

### Race control

Race control can start, pause, resume, abort and restart a race; chaos is a pause that stops all lanes. The race profile sets:

- whether the running lap continues through a pause or restarts;
- whether a time race's clock runs or stops (a new profile in the editor: runs, but stops once a race in heats is chosen, until the user sets the clock; `chooseMeeting` in `ui/src/lib/profiles/race.ts`).

Aborting comes in two kinds:

- *discard* (false start, change settings; no result);
- *end with result* (`Race::end`; drivers not at the finish are classified with their laps).

Restart throws the run away and goes back to setup with the same choices; the race begins again only when race control presses Start (announced as a restart). A run that was already over keeps its result.

### No lost races

Race state is persisted continuously and can be resumed after a crash or disconnect (see [Crash recovery](#crash-recovery)).

### Latency target

The display updates within 200 ms of a pass (measured as described in [Latency](#latency)).

### Hardware-dependent features

Refuelling, chaos button, relays and start lights are driven by the track profile and hidden when the hardware is absent.

The lane count can be set from 1 to 16 (`MAX_LANES`, defined once in `slotpilot-core` and used by the store and the wiring). The other copies are held to it:

- the UI's in `ui/src/lib/profiles/track.ts`, held to the track schema by `track.test.ts`;
- the schemas, held to it by the store's `tests/schema.rs`;
- the database's CHECKs on lanes, by `lanes.rs`.

The simulator offers 8 lanes (`SIMULATOR_LANES` in `slotpilot-cc-sim`; the store keeps its own, tested equal in the server's `connector.rs`), so a track profile whose main device is the simulator has at most 8 (parser, schema and UI refuse more).

### Auth

- Local users only, Argon2 password hashes.
- Programs log in with API tokens that administrators make, each with a role.
- There are two roles, administrator and race control (`Role` in the store's `users.rs`); spectators and drivers need no login.
- The display and phone views must work without logging in.
- An administrator's password can be reset from the command line (`reset-password`, [users-and-api.md](users-and-api.md#the-first-administrator-and-a-forgotten-password)).

Details are in [users-and-api.md](users-and-api.md).

## Core types and the WebSocket protocol

The core stays free of serialization and I/O; the server translates its types for the wire.

### Locking

`slotpilot-core` has no serde and no I/O. Its `sync.rs` holds the one poison-tolerant way to lock, used in every crate (a lock poisoned by a panic elsewhere is taken as it is):

- `LockExt::lock_or_recover` for a `Mutex`;
- `RwLockExt::read_or_recover`/`write_or_recover`;
- `CondvarExt::wait_timeout_or_recover`.

Never write `.lock().unwrap_or_else(…into_inner)` or a local `lock` helper.

### Protocol types

The server maps core types to its own DTOs in `crates/slotpilot-server/src/protocol/`; that module defines the WebSocket JSON protocol. Its `mod.rs` re-exports the messages, which are in one submodule per topic (`commands.rs`, `messages.rs`, `snapshot.rs`, `status.rs`, `devices.rs`, `penalties.rs`, `podium.rs`, `start_lights.rs`, `meeting.rs`, `track.rs`, `refs.rs`, `events.rs`, `standings.rs`, `fuel.rs`), and its tests are in `protocol/tests/`.

- Its types derive `ToSchema`.
- `ServerMessage` (with everything in it) and `ClientMessage` (as `Command`) are components of the API specification, from which the UI's types are generated (`ui/src/lib/protocol.ts` aliases them).
- After changing a message: the specification file and `pnpm gen:api`, as for the HTTP API (see [HTTP API description](users-and-api.md#http-api-description)).

## Connections

A connection is how a track's hardware reaches the service: events come in, and the controller's clock stamps everything.

A connector hands the server a `Connection`:

- a blocking `Receiver<TrackEvent>` (read on its own thread);
- and a `Controller` whose `now()` is the controller clock.

Every race control command is stamped with `controller.now()`, never the host clock. A lane is the controller's slot (the car's id on a digital system); the session ignores events of lanes the track profile does not have (`TrackEvent::lane`).

### Track events

- Passes and leaves of the start/finish sensor.
- Passes of timing points between start/finish and start/finish (`Sector`, numbered from 1; journaled and logged as `sector` in the event log).
- A speed trap's two sensors (`SpeedTrap` with the times of entry and exit, feature `speed_trap`).
- `RefuelEnter`/`RefuelExit`: a car reaches or leaves its lane's refuel point apart from start/finish (a refuel sensor active and free again, or a refuel zone's entry and exit; the connector maps the wiring).
- Chaos buttons and switches.
- Start buttons held long enough (`StartButton`), which the app turns into race control's start or resume ([racing.md](racing.md#start-buttons)).
- Presses of a lane's ready button (`Ready`), which mark the lane ready before a race or heat ([racing.md](racing.md#ready-buttons)); not journaled.

### Clock samples

A controller may give `ClockSample`s (`Controller::clock_sample`, default `None`): host `Instant` before a request, the device time, host `Instant` after. The narrowest since the last call is kept in a `BestSample`. Where they come from:

| Controller | Clock samples |
|---|---|
| the simulator | exact |
| the Due | from the answers the connector can time (`polled_at`): not one that came late, nor those right after it or a timeout, while answers to earlier requests may still be on the way (the port is emptied before each request then) |
| the USB box | only from some of its answers, so its clock is matched more coarsely; not the first after a timeout, before which an answer the timeout cut off is read and dropped |
| OSRP | from a `PING` sent at least every second (the spec: the time of a `PING` answer is when the device read the command) |

### Third-party connectors

The interface is documented for third-party connectors in `crates/slotpilot-cc` (rustdoc and a README whose example connector runs as a doctest); keep both in step with what the service expects.

## The session and live messages

Every client (browsers and other programs alike) sees the race through two WebSocket messages, and the service keeps each client's feed alive and in order.

`session/` holds the race and is tested without a network. Its `mod.rs` has the types; the methods of `Session` are in one submodule per topic (`setup.rs`, `run.rs`, `qualifying.rs`, `heats.rs`, `start.rs`, `changes.rs`, `pits.rs`, `power.rs`, `devices.rs`, `events.rs`, `penalties.rs`, `announce.rs`, `commands.rs`, `ready.rs`, `result.rs`, `lap_notes.rs`, `recovery.rs`, `snapshot.rs`, with the conversions to DTOs in `dto.rs`), and its tests are in `session/tests/`, also by topic. `app/` parses client messages (`commands.rs`) and broadcasts over one `broadcast` channel to every client (`publish.rs`). Its `mod.rs` has `App`; the other methods are in one submodule per topic (`settings.rs`, `journal.rs`, `profiles.rs`, `backup.rs`, `entrants.rs`, `publish.rs`, `devices.rs`, `diagnostics.rs`, `results.rs`, `lap_log.rs`, `replay.rs`, `events.rs`, `commands.rs`), and its tests are in `app/tests/`, also by topic.

### Snapshot and status

- **`snapshot`**: only the race (kind, state, race profile, mode, fuel, clock, track with lanes, drivers, cars and teams, standings, practice, qualifying, meeting, start lights, track power, power cut, chaos switches, penalties, corrections, podium) and the setup choices every browser of race control shares (such as the name of the next run). It is sent complete after each change and 10 times a second while a race is live or the start lights count down.
- **`status`**: what changes rarely, sent before the snapshot and only when it changed (`App::publish_status` compares it with the status last sent).

`Status` holds `speech`, `devices`, `recovery`, `mini`, `penalty_rules`, the profile lists `profiles`, `backup`, `lap_log_failing` ([the lap log](results.md#the-lap-log)), `signups` and `appearance` (the theme chosen per area and its revision, [extensions.md](extensions.md#choosing-the-status-and-the-revision)). `Session::status` gives it with the links' states and the speech settings.

The device list is made by `devices::device_list`: every device of the chosen track profile as a `DeviceDto` with

- its id, name, kind, `main`, `on_failure`, error and where it is;
- `state` (`DeviceState`), the state of its own link: `connecting`, `connected`, `failed`, `testing` or `updating` (its firmware);
- `clock` (`DeviceClock`: `main`, `synced`, `syncing`, `unsynced`);
- `timing_inputs`;
- `accuracy_ms`: ± ms once synced, with both fits' errors added, else null.

Browsers never get deltas. Reading has no roles: every client gets the same messages; only `error` goes to the client whose command was refused. The UI keeps `snapshot` and `status` side by side in `Connection` (`ui/src/lib/connection.svelte.ts`).

### Feeds

Each WebSocket is served by a `Feed` (`App::feed`, `live.rs`): first the status and the snapshot, then every broadcast message. A browser too slow to take them (`RecvError::Lagged`) gets the current status and snapshot again and goes on with messages sent after them (`resubscribe`), so the status, sent only on changes, is never lost.

Whatever locks the session or the database runs off the runtime's workers (`spawn_blocking`):

- each WebSocket command with its login check;
- a new client's feed;
- and each step of the tick, start lights and clock sync loops in `main.rs`.

So a long wait for the database (a backup, statistics) holds up no other client. Every one of these loops skips the ticks it missed in such a wait (`MissedTickBehavior::Skip`) rather than catching up in a burst, which for the tick would send a burst of snapshots that slow displays could not take.

### Dead connections

A Wi-Fi stall tells neither side, and TCP waits long before it tries again once the Wi-Fi is back.

- **Service side.** `live.rs` (`Timing`) therefore sends every client the message `heartbeat` every 2 s, whatever else goes out (browsers cannot see pings), and with it a numbered ping.
  - A client that neither answers nor sends anything, or does not take a message, for 30 s is dropped.
  - 30 s is long, for programs that do not read for a while; displays give up by themselves much sooner.
- **Browser side.** `Connection` gives up a socket after 6 s of silence (`SILENCE_LIMIT_MS`), without waiting for its `onclose` (its late events are ignored by the attempt's number). Then it:
  1. asks `/api/me` (at most 2 s, a hanging check is repeated at once);
  2. and opens a new socket (at most 3 s).

  A timer that fires late means the page itself slept: then, and when the page is shown again or the network is back (`visibilitychange`, `pageshow`, `online`), an overdue connection gets 1 s to prove itself before it is given up.
- **Size.** A client's message (and frame) may be at most 64 KiB (`MAX_MESSAGE`); a larger one ends the connection, so no client without a login makes the service hold large messages. Commands are far smaller: the largest, `set_entrants`, takes under 100 bytes per entrant.
- **Commands.** Commands without a connection are dropped, never queued, and show the lost message.
  - One that TCP held up in a stall and delivers later is refused with `too_late` (a ping unanswered for over 3 s).
  - That holds for every command but `chaos`, and only from clients that name themselves, as the UI's pages do with `/ws?display=` (`control`, or the view's id and lanes, as for the probes).
- **Log.** The same name goes into the log: one line at info when a client connects and one when it ends, with:
  - its address (of the TCP connection; no forwarded headers are read);
  - how long it was connected;
  - why it ended (`End`);
  - and how many messages it missed.
- **Speech.** When the connection is lost a view drops what its speech still has waiting; missed announcements are not sent again.
- **Warning.** The chaos button and the phone view turn red, and sound an alarm and vibrate, once the connection has been lost for 2 s ([ui.md](ui.md#the-warning-of-a-lost-connection)).

### Documentation of the protocol

The OpenAPI specification's info description says what goes which way over `/ws`, and `docs/API.md` (the API for other programs) says it again for users with examples; keep both in step with the code.

## Who gave a command

Every command that changes a run records who gave it, in the run's event log and in a log of commands that race control and administrators can read.

`App::command` takes a `Sender` (role and `CommandGiver`: the name of the user, or of the API token with `token: true`; `None` without a login).

- The session does the work inside `given_by(giver, action, …)`, which keeps the giver for the events and journal entries the work makes and, if it succeeded, a `LoggedCommand`.
- `unattended` takes the giver away for what the service does on its own (penalties of the race profile, planned driver changes, the pause after a crash), so those name nobody.

### In the run's event log

- `by` is set on the events that are commands (`ResultEventKind::is_command`), public like the result. It is also in the result schema, the columns `by` and `by_token` of `events.csv`, the log page and the printed result.
- `by` is also on the journal entries, so a replay names them again; older results and journals without it stay readable.
- A start by the lights names who started the countdown.

### In the log of commands

The store's `command_log.rs` keeps it (table `command_log`, one JSON document per entry with names as text, so entries outlive users, runs thrown away and results deleted).

The server's `command_log.rs` writes it after the command (`App::log_commands`, and `result_api.rs` for saved results); a failed write is only traced and never stops a command.

- **Recorded:** whatever changes a run (start, pause, chaos, resume, end, discard, restart, recovery, driver change), penalties, corrections, deleting a result, and race control marking a lane ready or not ready (`mark_ready`, `mark_waiting`); only what took effect, but for the presses of a start button that started nothing. A start of race control that not everyone was ready for keeps the lanes not ready (`not_ready`, counting from 1; left out otherwise, so entries written before read as none).
- **Never recorded:** setup choices, back to setup, simulated passes, presses of ready buttons, certificate texts, configuration, roster or users.

A new command of that kind needs a `CommandAction`.

`command_log_api.rs` serves:

| Route | Parameters | Role |
|---|---|---|
| `GET /api/command-log` | `before`, `limit` | race control and administrators |
| `GET`/`PUT /api/settings/command-log` | `keep_days`, `null`: for good, the default | administrators |

`App::expire_command_log` removes expired entries at the start and every hour (`EXPIRE_INTERVAL` in `main.rs`), and at once on a change of the setting.

A start or resume by a start button at the track has no giver but the button (`LoggedCommand::button`: the device's name then, the input); a press that started nothing is logged too, with `refused`, the reason (`StartRefusal`), under the action it would have been. Entries written before have no `button` and read as `null`.

The page is `ui/src/CommandLogPage.svelte` (`/command-log`, `view_command_log`), with `CommandLogSettings.svelte` for administrators and the words in `ui/src/lib/commandLog.ts` and, for start buttons ("Started by button (Main · input 9)", "Start by button refused: …") and starts not everyone was ready for ("Started anyway (lanes 1, 3 not ready)"), `ui/src/lib/startButtons.ts`.

## Setup choices

What race control chose in setup survives a restart of the service.

- `Session::setup_choices` and `restore_choices` handle them (`SetupChoices`: the [field](drivers-cars-teams.md#the-field) by id (`entrants`) with the lanes of its entries and the cars of lanes without a driver (`lanes`), the order drawn for a [qualifying by turns](racing.md#qualifying-by-turns), `qualifying_draw`, the start order of the last qualifying, `qualifying_result`, each driver's best lap in it in ms, `qualifying_best`, for the gaps of a [pursuit race](racing.md#pursuit-races), the name of the next run, `next_run_name`, see [Names of runs](results.md#names-of-runs), and the lengths set in place of the race profile's, `lengths`, see [The length in setup](racing.md#the-length-in-setup)).
- Fields added later have serde defaults, so choices kept by an older version still load (`qualifying_best`, `qualifying_draw`, `next_run_name` and `lengths` missing: none). Choices without `lanes` are those of 0.3.0 or before, see [Updating from 0.3.0](drivers-cars-teams.md#updating-from-030); they may also name a `series`, see [there](results.md#updating-from-030).
- `app/journal.rs` writes them as JSON to the `setup_choices` setting whenever they change and restores them on start, before a journaled run is offered for recovery.
- Beginning a race evening writes the evening and the choices it sets up in one transaction ([Beginning an evening](results.md#beginning-an-evening)).

## Crash recovery

A run under way survives a crash of the service: it is journaled in the database, and after a restart race control can continue it, paused.

The journal knows nothing of race evenings. An open evening is in the database with the id of the run under way for its section, written as the run begins, so the run recovered still counts for it ([Following the session](results.md#following-the-session)).

### The journal

While a run is under way the session journals it (`journal.rs`):

- a `Begin` entry with the profiles as JSON, lanes, entrants (the field), the lane of each (`places`, missing in journals of 0.3.0 and before) and start order, in a [qualifying by turns](racing.md#qualifying-by-turns) the order drawn (`qualifying_draw`; missing: everyone on their own lane, as in 0.3.0), in a pursuit race the start gap of each lane in ms (`start_gaps_ms`, worked out from the qualifying when the run began; empty otherwise and in older journals, which then start everyone together), and on a Carrera Control Unit how the run keeps its fuel (`control_unit`, see [Fuel on a Control Unit](racing.md#fuel-on-a-control-unit));
- then every accepted command and every pass, leave, sector, speed trap and refuel point entry and exit with its device and its time on the race clock, and run ids; the metre laps race control entered (`MetreLaps`, see [The metre lap](racing.md#the-metre-lap)), the positions noted between heats (`Positions`), an early end with the metre laps still open (`EndWithMetreLaps`, instead of the command) the end of a heat that ended by itself instead (`HeatRolledOut`) and a penalty waiting for the next heat's start (`PenaltyWaits`) too.

`app/journal.rs` writes the entries through `slotpilot-store/src/journal.rs`, and the race clock at most once a second. Both are taken from the session in `App::publish` together and written in one transaction (`Database::write_journal`, all or nothing; the journal mode and `synchronous` stay SQLite's defaults). Leaving the run clears the journal. A write that fails (e.g. a full disk) loses nothing: `JournalBacklog` (`journal.rs`) holds its changes, logs once, and writes them first at the next publish, so the journal keeps every entry in order (what came before a clear is dropped, since the clear makes it moot).

### Publishing in order

One publish runs at a time (`App::publishing`):

- it is held through the whole publish and while a new browser's first status and snapshot are made;
- it is taken before every other lock, never while holding one.

So the journal, the results and the messages to the browsers follow the session's changes in order, whichever thread (device, tick, WebSocket, HTTP) publishes. `publish_status` makes the status while holding `status_sent`.

### Recovering a run

1. On start, `App::new` reads the journal and `Session::offer_recovery` replays it on a scratch session. A journal of a version before 0.1.0 (its `Begin` with a rules version below `OLDEST_RULES_VERSION`, 4, or none) is not replayed: it is cleared with a warning in the log, and its run is not offered.
2. A run not over is offered in the status's `recovery`. A run over in the journal is not offered but hands its results over the same way as below.
3. `recover_run` replays it for real (no announcements), pauses it at the last known time and shifts the new controller clock onto the old race clock (`ClockShift`), since the controller clock may start again from zero. A race whose time ran out for the metre lap by then is not paused: the pause advances it first, so it waits for the metre laps again.

The results the replay rebuilds are handed over as `ResultChange::SaveIfMissing`, last of each kind and heat. `App::missing_results` saves those whose run has none of that kind and heat, and replaces those whose saved one has other penalties or corrections (by id and whether each still counts: the only changes that save a result again), since the service may have stopped after writing the journal and before saving them, or saving them again after a penalty. The journal is written first, so the rebuilt result is never older. Nothing else is compared, since a replay may time events a millisecond apart from the run.

The replay also notes the laps for [the lap log](results.md#the-lap-log) again, whose rows of the run they replace.

The `Begin` entry holds the race profile with the lengths race control set in setup ([The length in setup](racing.md#the-length-in-setup)), so a run continues with the length it began with, whatever setup holds by then. Back in setup, `choose_stored_race` takes the stored profile again, with the lengths of setup.

### Rules versions

A race profile missing a setting, or the race logic itself, may mean something else in a later version.

- `Begin` records `RULES_VERSION` (`journal.rs`, 0 in journals without it).
- Raise it with such a change and have `Session::restore` keep to the old rules for older journals, down to `OLDEST_RULES_VERSION` (4, that of 0.1.0); older journals are not continued (see above).
- `Session::rules_version` holds the journal's version for the run, this version's for a run begun from setup.

So far:

- a race, mini race or race in heats begun before version 5 counts laps added by hand to a lane that completed laps of its own as completed at its last pass, so they win a tie against a later last pass;
- a race or mini race begun before version 6 places a car on a lane without a driver by its laps, so it may lead and, with the finish after the leader, finish the others;
- a race, race in heats or practice begun before version 7 with rain and without tire wear has no tires ([Seed and replay](racing.md#seed-and-replay));
- one begun with version 7 changes tires without wear at every long enough stand, also when they suit the weather;
- one begun before version 11 draws its rain at random on the grid of its race profile file.

### Determinism

The race logic must stay deterministic for the replay: anything random (start order draw, run ids) is journaled, and so is what comes from outside the run, such as the start gaps of a pursuit race.

The wall clock is such an outside thing: a command reads it once (`Session::utc`, kept in `command_utc` while the command is applied), so the run or heat it begins starts at the very time its journal entry records, and a replay gives a heat's result the same start. The session's tests read a wall clock that is a second later at every look (`ticking_clock`), so a second read where one belongs fails every time, not only when a second begins in between.

## Latency

Latency is how long a pass takes to show. `latency.rs` keeps it as an upper bound per display.

- **On and off.** Measuring is off until an administrator switches it on on the track test page (`PUT /api/diagnostics/latency` with `{on}`, `App::set_latency`, `Diagnostics::latency_on`). It is not stored, so it is off again after a restart; switching off forgets the probes sent, not the measurements.
- **Probes.** While it is on, after the snapshot of a pass `App::track_event` sends `probe` (`id`). Every browser answers `probe_ack` with its `display` once it has drawn the snapshot (`ui/src/lib/probe.ts`: `control` for race control, else the id of its view and its lanes, such as `slotpilot-tv 1,3`; the chooser does not answer).
- **Names.** The service keeps up to 128 characters of a display's name (`latency::MAX_DISPLAY_NAME`; the name in the log from `/ws?display=` has the same limit), and cuts longer ones. That leaves room for a long view id with most of its lanes (the longest of a view built in, `slotpilot-columns` with 15 of 16 lanes, has 54; `probe.test.ts` checks it), so that two displays whose names differ only near the end stay two. Older pages send shorter names, which stay as they are.
- **Measurement.** The pass's age on the controller clock when it arrived (`controller.now()` minus its time), the service until the broadcast, and the round trip.
- **Results.** Over 200 ms is logged as a warning, else at debug. `Diagnostics::latency` shows them on the track test page; `DELETE /api/diagnostics/latency` clears them.

## Chaos

The `chaos` command (WebSocket or `POST /api/commands`) is the only one that changes something and needs no login (`required_role` returns `None`, as for `probe_ack`; `call_chaos` in `permissions.ts`). It pauses what runs, and only race control resumes, or a start button at the track, which needs no login either, as physical access is enough ([racing.md](racing.md#start-buttons)).

## Serving the UI and the handbook

The service serves the built browser UI and the handbook itself, beside the API. [building.md](building.md) says how to build them.

### Where the files come from

- **The UI** is `ui/dist/`, which `pnpm build` writes. `crates/slotpilot-server/src/ui.rs` serves it with `rust-embed`:
  - release builds carry the files inside the binary;
  - debug builds read `ui/dist/` from disk at run time;
  - and `SLOTPILOT_UI_DIR` names a folder that wins over both.

  A binary built without them answers every page with a hint on how to build them (`MISSING_TEXT`). A file ending in `.d.ts` (the type file for plugins, [plugins.md](plugins.md#the-type-file)) is served as `text/plain; charset=utf-8` (`type_files_as_text`), not as the video type of `.ts`.
- **The handbook** is `docs/user/book/`, which `mdbook build docs/user` writes with `site-url = "/docs/"` (`docs/user/book/` is ignored by git). `docs.rs` serves it under `/docs` the same way:
  - embedded in release builds;
  - read from disk in debug builds;
  - `SLOTPILOT_DOCS_DIR` a folder that wins.
- `build.rs` makes Cargo rebuild the service when `ui/dist/` or the book changes, and warns when a release build has either missing; `packaging/build.sh` refuses to build without them.

### What both share (`assets.rs`)

- `Source` (`Dir`, `Embedded`, `Missing`), picked by `choose` from the variable and whether files are embedded (`has_index`).
- `embedded_file`: an embedded file with its type and ETag, `304` when the browser has it already, and the `Cache-Control` asked for.
- `is_inside`: no empty, `.` or `..` part, no backslash, colon or NUL, so no path leaves the files. A folder is served by `tower-http`'s `ServeDir`, which checks the decoded path itself.
- `missing`: 503 with a plain text saying how to build what is missing.

### The handbook's routes

- `/docs` redirects (307) to `/docs/`, where the book's relative links work.
- `/docs/` and a path ending in `/` give that folder's `index.html`.
- An unknown path gives the book's `404.html` with status 404 (without an ETag).
- A file whose name carries mdBook's hash (eight hex digits after a dash before the first dot, such as `book-609e4cb8.js`; never a page) may be kept a year (`immutable`); everything else is `no-cache`.
- Only `GET` and `HEAD`.
- Its routes come before the UI's fallback, and `is_page` in `ui.rs` leaves out `/docs`, so no path there ever gets the app's `index.html`. Like every static file it is public.
- Without a book (none embedded, or the folder has no `index.html`), every path under `/docs/` answers 503 with its `MISSING_TEXT`.

Tests use the fake book in `crates/slotpilot-server/test-docs/` (embedded) and copies of it in a temporary folder.

### The content security policy of the pages

Every page of the app (`index.html` under any path `is_page` takes, and `/index.html`) carries a `Content-Security-Policy` header, set by `with_policy` in `ui.rs` (`page_policy`):

```text
default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline';
img-src 'self' data: blob:; font-src 'self' data: blob:; media-src 'self' data: blob:;
connect-src 'self' ws://<host> wss://<host>; frame-src 'self'; worker-src 'self' blob:;
object-src 'none'; base-uri 'self'; form-action 'self'
```

- Everything a page loads comes from the service itself: the app's files, the files of packages (`/api/extensions/…`), the modules of plugins among them ([plugins.md](plugins.md#serving-a-plugins-files)). Nothing from other sites: code in the browser cannot fetch from or connect to them.
- **It is no boundary for code on the page.** The policy governs what a page loads and connects to, not where it goes: code on the page can still navigate it or open a window to another site and carry data in the address (only forms are held to the service). Nor does it shield anything within the service: a plugin's module runs in the page with the login of whoever looks at it ([views.md](views.md#one-window-no-isolation)).
- `'wasm-unsafe-eval'`: the HEIC decoder (`lib/photo.ts`) compiles its WebAssembly. No `'unsafe-eval'` and no inline scripts: the built `index.html` loads one module.
- `style-src 'unsafe-inline'`: Svelte's `style=` attributes, the CSS of the grid of layouts, and the `<style>` elements the app writes (the theme's CSS from the generator, the fonts of certificate designs).
- `data:` and `blob:` for images, fonts and sounds: files chosen and not saved yet (photos, the converted HEIC, images of layouts and themes, fonts of themes, winner melodies), speech, and pictures the app draws.
- `frame-src 'self'`: the previews of race views, themes, layouts and certificates in a frame.
- `form-action 'self'`: a form sends only to the service. This closes one way out of the page, not the others (see above).
- `connect-src` names the WebSocket at `<host>`, the request's `Host` header, as older WebKit versions do not count `ws:` as `'self'`. A host that is not a host name or address with a port (`is_host`: letters, digits, `.-:[]`) is left out, so nothing a request sends gets into the policy; `'self'` then covers the connection in current browsers.
- **No `frame-ancestors`** (and no `X-Frame-Options`): pages of other sites may show the race views in a frame.
- The handbook (`/docs`), the API description (`/api/docs`), the files and the API get no such policy; SVG images keep their own strict one (`SVG_POLICY`).

### Compression

Answers over HTTP (the UI and the API, not the WebSocket) are compressed with gzip or Brotli, as the browser accepts (`compression.rs`, `tower-http`, level 4, which stays quick on a Raspberry Pi). Images (but SVG), event streams, ZIP files and answers under 32 bytes are sent as they are.
