# Track and race profiles

How track and race profiles are kept as JSON files and edited in the browser.

- [Overview](#overview)
- [Profile files](#profile-files): the format, the UUIDs, devices, connections, start lights, start modes and pursuit starts in race profiles, lanes, buttons, the parser's checks, refuel points in the core, loading.
- [Profile editing](#profile-editing): the API and storage, default profiles, the track and race profile editors, schemas, export and import, track logos.

## Overview

Track and race profiles are JSON files in the data folder, one file per profile, read and checked by the parser in `slotpilot-store`.

The parser is the store's `profile` module (`crates/slotpilot-store/src/profile/`), one file per part, each with its tests:

- `mod.rs`: `ProfileError` and what both kinds of files share (reading a file and checking its format and version, writing it, small checks of values);
- `uuid.rs`: reading the UUID of a file and writing it into one ([UUIDs](#uuids));
- the track profile: `track.rs` (`TrackProfile`, its file and the sensor bounce rule), `devices.rs` (device ids and the checks of the list of devices), `controller.rs` (`ControllerChoice`, `OsrpTarget` and the pins each kind has), `start_light.rs` (start lights at outputs and of LEDs), `lanes.rs` (refuel points, timing points, speed traps) and `wiring.rs` (pins, the buttons at the track and their older file forms, `relay_power` and the wiring check);
- the race profile: `race.rs` (`RaceProfile`, its file, practice and qualifying), with a file per section: `race_format.rs` (meetings, knock-outs, pursuit starts), `race_start.rs` (start lights and start modes), `penalties.rs`, `pit_stops.rs`, `driver_changes.rs`, `fuel.rs`, `tires.rs` (tires and rain) and `driving_style.rs`; `mini_race.rs` is `MiniRace`; `length.rs` the lengths race control may change in setup (`RunLength`, `LengthOf`, `Lengths`, `RaceProfile::with_lengths`, see [The length in setup](racing.md#the-length-in-setup));
- `test_support.rs`: the helpers the tests share.

- A track profile describes the track:
  - the devices it is wired to;
  - how each device is connected;
  - how each lane is wired (sensors, power, refuel point, timing points, speed trap);
  - the buttons at the track (chaos and start).
- A race profile sets the rules a run is raced under.

Where they are used:

- From a track profile, `connector::wanted_devices` makes one `WiringConfig` per device for the connectors.
- `slotpilot-core` uses the lanes' refuel points.
- The server's `profile_api.rs` serves the profiles to the browser, where `ui/src/ProfilesPage.svelte` edits them, and writes them back through `ProfileDir`.

Profiles take effect only in setup: a profile is chosen or reloaded only there, and edits made during a run apply on the next return to setup (see [API and storage](#api-and-storage)).

## Profile files

### Files and format

- Profiles are files in `<data dir>/tracks/` and `<data dir>/races/`, one per profile. The file name without `.json` is the id.
- Each file starts with `"format"` (`slotpilot.track` / `slotpilot.race`) and `"version"`:
  - 2 for track profiles (`schemas/slotpilot.track.v2.schema.json`);
  - 1 for race profiles.

  Format and version are checked before the rest.
- Unknown fields are rejected to catch typos.
- A track profile of version 1 (one `controller` instead of a list of devices, only before 0.1.0) is refused as any version not supported (`ProfileError::UnsupportedVersion`). It is never converted.
- Times are in seconds (`min_lap_s`, `duration_s`), since people edit these files by hand for now.
- A race profile may set `scale` (the denominator of 1:n) for every car. The snapshot's track lanes carry the scale that applies (`scale`: the race profile's, else the car's own).
- A race profile's `time_end` says what a time race does when its time runs out: `finish_lap` or `metre_lap` ([The metre lap](racing.md#the-metre-lap)). It is written only for `metre_lap`, so a file without it, as every file before it existed, finishes the lap as before, and the file stays readable by older versions where it can.
- A track profile's `marks_per_lap` (1 to `MAX_MARKS_PER_LAP` 100,000) says how many marks a lap has for [the metre lap](racing.md#the-metre-lap). It is optional and written only when set; the version stays 2. 0.3.0 and older refuse a file that has it, as they do any unknown field.

### UUIDs

Every profile has a `uuid`: which profile it is, on every installation and whatever its name or id. Within one installation profiles are still named by their id; the UUID is for telling them apart or finding them again in what comes from another one. It is optional in the file and its schema, in the usual form with hyphens; no two profiles of a kind in a data folder have the same. The format versions stay; 0.3.0 and older refuse a file that has one, as they do any unknown field.

`ProfileDir` sees to it, so every profile it loads or saves has one (`TrackProfile::uuid` and `RaceProfile::uuid` are `None` only for one not from there, such as a mini race's):

- **Loading** (`settle_uuids`): a file without a UUID, e.g. of an older version or written by hand, gets a random one (version 4), written into it at once and atomically. Only that line is added, after `version` (`with_uuid`); the rest stays as it is written, older forms included. One that is no UUID is replaced the same way and never costs the profile. This covers the first start after an update, **Reload profiles**, and restored backups, whose profiles are loaded in the staging folder before they take their place.
- **A file that cannot be written**: the profile is used all the same, with one line in the log. It keeps its UUID as long as the service runs, and every load tries to write it again; a file that changed since it was read is left for the next load too.
- **Two files with the same UUID**, e.g. one copied by hand: the one with the shortest id keeps it (counted in characters), among those of the same length the first in alphabetical order; each other gets a new one. A copy's name mostly adds something to the original's. To be sure which one is the original, delete the `uuid` line in the copy.
- **Changing** a profile keeps its UUID, also under another name. So does renaming its file, and a future conversion to another format version must.
- **A new profile**, the default profiles and a copy made in the UI among them, gets a new one.
- **Importing a file** takes the file's UUID, also when it replaces a profile: a club that moves its profile to a second computer has the same track on both, even if each computer had given it a UUID of its own before. Replacing with a file without one keeps the one here. If another profile here has the file's already, a new profile gets a new one, being a copy, and a replaced one keeps its own.

The lock of `ProfileDir` (`unwritten`) is held while files are read or written, since loading may write too: a load beside a save would otherwise put the old content back.

Clients of the API only read the UUID: `create` and `update` in `profile_api.rs` drop the one sent (`Kind::drop_uuid`), an invalid one is refused as any invalid value.

For what comes from another installation:

- `Profiles::track_with_uuid` and `race_with_uuid` find a profile by its UUID.
- A saved result keeps the UUID of its track; `OwnTracks` finds the profile it belongs to ([results.md](results.md#the-track-of-a-result)).
- `RaceProfile::content` and `TrackProfile::content` are the file without the UUID (the id is never in it): equal for two profiles that say the same, name included, such as the default profiles of two installations, whose UUIDs differ. Compare only what this version wrote of both, after parsing them, since a file may hold an older form. The data import keeps a hash of it to see whether a profile it made was changed since.
- A run begun before the update has no UUIDs in its journal; recovering it takes those of the profiles with the same ids.

### Devices

A track profile lists the devices the track is wired to in `devices`: 1 to `MAX_DEVICES` 16 entries of `DeviceProfile`. Each has these fields:

- `id`: a `DeviceId`, 1–32 of `a-z0-9_-`. It is made from the name when the device is added and never changed, since pins name it.
- `name`.
- `main`.
- `on_failure`: `pause` or `warn` when its connection fails in a race. It has no effect on the main device, whose failure always pauses.
- `connection` (see [Connections](#connections)).
- `start_lights` (see [Start lights](#start-lights)).

Rules for the list:

- Ids and names are unique.
- At most one simulator and at most one device on the Raspberry Pi's own pins.
- Exactly one main device. It must have a clock (every kind so far has one), and its clock is the race clock.

`TrackProfile::main_device`, `device` and `devices_in_use` look devices up.

Every device is connected. `connector::wanted_devices` gives each device a `WiringConfig` of its own with:

- all lanes of the track, so lanes count alike on every device:
  - `LaneConfig.sensor` is an `Option`; a lane without one on that device makes no passes there;
  - `timing_points: Vec<Option<Input>>` keeps every point's place, `None` where the point is on another device, so sector numbers hold;
- only the pins on that device;
- its chaos buttons and switches and its start buttons, with the hold time;
- all its start lights.

`WiringConfig::validate` checks it as the track profile's parser does: lanes may share a relay, `ConfigError::RelayLevels` when they switch it on at different levels, and `ConfigError::OutputTwice` for a lamp on an output another lamp or a relay uses. The service switches a shared relay by one rule, see [The session's devices](controllers.md#the-sessions-devices).

A wiring the device cannot use is `Wanted::Unusable` (`ControllerError::Wiring`) rather than run without a relay or button.

### Connections

A device's `connection` says how the service connects to it, by its `kind`:

| `kind` | Fields | Notes |
|---|---|---|
| `simulator` | `"halts": true` (optional) | With `"halts": true` it plays a controller that stops all cars at once instead of switching a relay per lane (`SimulatorOptions`, `SimOptions` in the simulator, set by `connector::run` with `Simulator::configure`). |
| `cockpitxp_arduino_due` | `port` | |
| `osrp_serial` | `port` | An OSRP device. Inputs and outputs are its pin numbers, up to 128, checked against the device's pins when connecting. |
| `osrp_tcp` | `host` (and `port`, default 7350) or a `uid` | With a `uid`: the device found on the network by mDNS wherever it is. `OsrpTarget` in the store holds it; its `new` checks it for the profile and the connector test, and its `parse` and `Display` read and write it in links. |
| `osrp_ble` | `uid` | The device over Bluetooth LE, found among those nearby (`ControllerChoice::OsrpBle`). It is paired in the operating system beforehand. |
| `cockpitxp_usb_box` | `box_number` (optional) | Only several boxes need a `box_number`: without one the service takes the only box plugged in, and with several it fails with `several_boxes`. A Cockpit-XP USB-Box has no input or output above 16. |
| `rpi_gpio` | none | The pins of the Raspberry Pi the service runs on: GPIO (BCM) 2 to 27, `RPI_GPIO_PINS`. A pin is either an input or an output, checked by the parser. |
| `carrera_cu_serial` | `port` | A Carrera Digital 124/132 Control Unit on its serial cable. It has no pins and can only be the main device; see [A Control Unit as the main device](#a-control-unit-as-the-main-device) and [Carrera Digital Control Unit](controllers.md#carrera-digital-control-unit). |
| `carrera_cu_ble` | `address` (optional) | The same over Bluetooth LE (Carrera AppConnect): at its Bluetooth `address` (on macOS the system's id), else the first one found. |
| `bepfe` | `port`, `relays` and `start_light` (optional) | A Bepfe-Impulselektronik on its serial port; see [A Bepfe-Impulselektronik](#a-bepfe-impulselektronik). |

#### Older kinds

Up to 0.2.0 the Cockpit-XP connectors were called `legacy_arduino_due` and `legacy_usb_box`. The old kinds are read for good wherever a connection is taken (profile files, imports, backups, the journal, the API): they are aliases in `ControllerFile`, and `deprecated` in the track schema and with it in the OpenAPI specification. They are never written or reported:

- Nothing rewrites the files at an update; a file gets the new kind when its profile is saved. 0.2.0 cannot read it then.
- In the UI, `currentConnection` (`lib/controllerConnection.ts`) turns them into the new ones, for a file or an address of the connector test kept from before.

#### A Control Unit as the main device

A Control Unit times its lanes itself (`check_control_unit` in `wiring.rs`, the schema's last `allOf` entry agreeing):

- its lanes are its cars 1 to `CARRERA_CU_LANES` (6), which need no sensors (`ControllerChoice::wires_lanes` is false);
- no lane has a sensor or a relay on any device, a refuel point apart from start/finish (`sensor`, `zone`) or a speed trap with sensors, since its times cannot be mixed with another device's and it switches no single lane;
- a lane has at most `CARRERA_CU_TIMING_POINTS` (2) timing points, without inputs: its check lanes (sensor groups 2 and 3) end sectors 1 and 2;
- other devices of the track carry buttons and start lights only;
- its start key is an entry of `buttons` (see [Buttons](#buttons)).

`TrackProfile::on_control_unit` tells it. The limits file gives `carrera_cu_lanes` and `carrera_cu_timing_points` to the UI.

#### A Bepfe-Impulselektronik

`relays` says how the box takes its relays: `standard`, the default and then not written, or `classic`. `start_light` names the light plugged into the box: `five_reds`, `four_reds_green` or `red_green`; missing: none ([what the connector does with them](controllers.md#bepfe-impulselektronik)).

It may be the main device or another. Beyond the checks of every device, the parser refuses what it cannot do:

- inputs and outputs above `BEPFE_MAX_PINS` (8, in the limits file as `bepfe_pins`);
- a refuel sensor, since it reports a pass and not how long a car stands, and any entry of `buttons` on its inputs (`only_passes` in `wiring.rs`). Start/finish, timing points, speed traps and the ends of a refuel zone are fine;
- `start_lights` on it: its relays carry no lamps, and its own light is `start_light`, which counts to `MAX_START_LIGHTS` (`DeviceProfile::start_light_count`).

The levels of its pins have no meaning and are read as `high` whatever the file says (`without_levels` in `track.rs`), so lanes sharing a relay never disagree about one.

Every uid, also from the network, links and the connector test, goes through `normalize_uid` in core's `device_id.rs`: 2–16 hex digits in pairs, kept in upper case.

### Start lights

A device's `start_lights` are `StartLight`s told apart by `kind`: `outputs` (lamps on the device's outputs, `LampOutput`s) or `leds` (`LedLight`, only the one light of an LED start light, see [LED start light](controllers.md#led-start-light)).

Each light has a `"type"`, the core's `LightType` (in the file `f1`, `traffic_light` or `drag_tree`; `LightTypeFile` in the store), which decides the lamps it may have:

| Type | Reds | Yellow | Ambers |
|---|---|---|---|
| `f1` | up to `MAX_RED_LIGHTS` 5 | one | none |
| `traffic_light` | one | one | none |
| `drag_tree` | one | none | up to `MAX_AMBERS` 3 |

- Each type may also have a green; at least one lamp is needed.
- A missing `"type"` is `f1`, and `f1` is never written, so files from before the types load as five-light start lights and are written back byte for byte as they were (`start_lights_of_the_installed_version_are_f1_lights_written_as_they_were` in `tests/installed.rs`). The format version stays 2.
- `"ambers"` (`StartLight::Outputs::ambers`, `LedLight::ambers`) are a drag tree's amber lamps from the top: outputs, or a list of LEDs per lamp, checked like the reds'.
- The parser's messages name the type and its limit (`check_lamps`); an amber's output counts among the outputs used twice.
- The connectors switch each light by the lamps of its type, ambers included (see [Lamps at the controller](racing.md#lamps-at-the-controller)): each shows the start modes of its type and stays dark in the others, but shows the green of race control and Le Mans and every pause. The status lists each device's light types (`DeviceDto.start_lights`), since race control cannot read track profiles.

### Start modes in race profiles

A race profile's `start_lights` section (`StartLightsFile`, read into `StartLightSettings`) gives each occasion, `race`, `qualifying` and `resume`, a start mode, the core's `StartMode`:

- In the file an occasion is `false` (none, the start is at once) or a start mode's name (`StartModeFile`: `f1`, `traffic_light`, `drag_sportsman`, `drag_pro`, `race_control`, `le_mans`; schema `$defs/start_mode`, in the API `RaceProfileStartMode`). `OccasionFile` reads both and says which names there are.
- `true` and a missing occasion are `f1`, so files from before start modes (on or off per occasion) keep their lights as five-light start lights (`start_lights_on_or_off_per_occasion_are_f1_or_none` in `tests/installed.rs`, with `tests/data/before-start-modes/`; a journal's `Begin` holds the profile the same way). Written again, an occasion names its mode or says `false`, which an older version cannot read. The format version stays 1.
- `le_mans` is refused for `qualifying` and `resume`, by the parser and the schema.
- New and default profiles count down with the five-light start before races and qualifying runs, not before resuming.
- A mini race's `start_lights` stays a boolean: five-light start lights before the start and before resuming.
- The editor (`ui/src/lib/profiles/race.ts`) has a `StartModeChoice` per occasion (`lightsRace`, `lightsQualifying`, `lightsResume`: a mode or `none`); `startModeChoices` offers `le_mans` only for `race`.
- Below each choice the editor names the start lights of the chosen track profile that show it and those that stay dark (see [Start lights that stay dark](ui.md#start-lights-that-stay-dark)).

### Pursuit starts in race profiles

A race profile's optional `pursuit` section, `{"order": "pursuit" | "handicap", "max_gap_s": 30}`, makes a lap race of one run a pursuit race (`RaceProfile::pursuit`, core's `PursuitRules`); missing or null, everyone starts together. Its checks against the rest of the profile and the editor are in [Pursuit races](racing.md#pursuit-races).

### Lanes

The track profile says how each lane is wired:

- `sensor`, `power`: the device's id, its input or output number and active level, `{"device", "input", "active"}`. The same number on another device is another pin.
- `length_cm` (optional): how long a lap on the lane is, in whole centimetres, passed on in the snapshot's track lanes for speeds.

Each lane may say where it refuels in `refuel`:

- missing or `{"kind": "start_finish"}`;
- `{"kind": "sensor", "sensor": <input>}`;
- `{"kind": "zone", "entry": <input>, "exit": <input>}`;
- `{"kind": "none"}`.

With the simulator as the main device the inputs may be left out.

Each lane may list `timing_points`: up to 8, each `{"sensor": <input>}`.

- Point n ends sector n; the last sector ends at start/finish.
- Lanes may have different numbers of points.

A lane may also have a `speed_trap`:

- `{"kind": "sensors", "entry", "exit", "distance_cm"}`, or
- `{"kind": "sector", "sector", "length_cm"}` (a lane with timing points).

### Buttons

Besides the lanes, `buttons` lists every button and switch at the track, any number, each on any device with inputs (`TrackButton` in `wiring.rs`, `ButtonFile` in the file):

```json
"buttons": [
  {"device": "due", "input": 9, "active": "low", "action": "chaos", "lane": 1},
  {"device": "due", "input": 10, "active": "low", "kind": "switch", "action": "chaos"},
  {"device": "relays", "input": 4, "active": "low", "action": "start"},
  {"device": "due", "input": 15, "active": "low", "action": "ready", "lane": 1}
]
```

- `device`, `input`, `active`: its input, as a sensor's.
- `action`: `chaos` pauses what runs ([Chaos buttons](racing.md#chaos-buttons), [Chaos switches](racing.md#chaos-switches)); `start` starts or resumes once held ([Start buttons](racing.md#start-buttons)); `ready` says that a lane's driver is ready to start, pressed again not ready any more ([Ready buttons](racing.md#ready-buttons)).
- `kind`: `button` (left out, the default) or `switch` (`ButtonKind`); only chaos may be a switch.
- `lane`: the lane of a chaos button, counting from 1 (`TrackButton::lane` counts from 0); left out for one of no lane, e.g. a marshal's. A chaos button of a lane names it in its pause and counts as that lane's own for the chaos penalty; a lane may have several. One input listed for several lanes is one button of them all ([Chaos buttons](racing.md#chaos-buttons)). A start button has none; a ready button always has one, and a lane may have several of those too.

A key of a device itself, the start key of a Carrera Control Unit, is an entry with `key` instead of `input` and `active`: `{"device": "cu", "key": "start", "action": "chaos"}`. It is a button of no lane, at most one per key and device, and only on a Control Unit (`ControllerKey`, `KeyButton`, kept apart in `TrackProfile::keys` and written first in `buttons`). Its `action` is `chaos` or `start`, never `ready` (`TrackProfile::key_action`, `chaos` without an entry, `KeyButton::DEFAULT_ACTION`); what each does is in [racing.md](racing.md#carrera-digital-control-unit). Older versions refuse such an entry, as they refuse every field they do not know.

The parser refuses a start switch, a start button with a lane, a ready switch, a ready button without a lane, a key that is ready and a lane the track does not have. A button's input may serve other purposes too, like every other input. `TrackProfile::chaos_buttons`, `start_buttons`, `ready_buttons`, `chaos_button(lane)` and `has_ready_button(lane)` pick from the list; the connectors get its chaos, start and ready buttons apart ([Controller connection](controllers.md#controller-connection)).

`start_button_hold_s` is how long a start button is held before it fires, one value for all (0.5 to 5 s, `MIN_START_BUTTON_HOLD`/`MAX_START_BUTTON_HOLD` in `track.rs`, which the limits file gives the UI; left out at the default, 1 s).

Ready buttons came after the one list: a file without them reads and writes as before, and only a file with one needs a version that knows `ready` (older ones refuse the unknown action).

Files from before the one list had buttons in three places: a lane's `chaos_button`, `chaos_buttons` (chaos buttons of no lane, both `{"device", "input", "active", "kind"}`) and `start_buttons` (inputs, never released). They are still read (`ChaosInput` in `wiring.rs`, `buttons` in `track.rs`) and become entries of `buttons`: the lanes' chaos buttons in lane order, then `chaos_buttons`, then `start_buttons`. The profile is written with `buttons` only, so the next save, and every export, has the one list (`chaos_buttons_of_version_0_1_0_become_buttons` in `tests/installed.rs`); a version before it cannot read such a file. A file with `buttons` and any of the older fields is refused, as it is unclear which it means. The schema has the older fields as deprecated and refuses them beside `buttons`; the format version stays 2, as the start lights' types and the start modes kept theirs.

### Checks of the parser

These are checked by the parser only, not the schema:

- A main device other than the simulator needs a sensor on every lane and the inputs of every refuel point, timing point and speed trap.
- Each of these inputs may be on any device (a lane's timing points may be on several), but a speed trap's two sensors and a refuel zone's entry and exit must be on one device.
- Every pin must name a device of the list and lie in its range.
- An input may serve any number of purposes, of one lane or several, buttons included, also at different levels: start/finish as the exit of the lane's refuel zone, say. Versions up to 0.3.0 refuse a file with a shared input ("input 3 of device \"main\" is used twice"); the format version stays 2, as no older file reads differently. How the connectors handle one is in [controllers.md](controllers.md#inputs-with-several-purposes).
- No output of a device may be used twice, also across start lights (ambers included). Only lanes may share a power relay (`check_wiring`): the same output of the same device, switched on at the same level by all of them; such an output is still no lamp, and a pin of the Raspberry Pi is still never both an input and an output. Lanes sharing a relay are switched together, see [Lane off at the finish](racing.md#lane-off-at-the-finish).
- All devices together have at most `MAX_START_LIGHTS` 16 start lights.
- A device other than the main one that switches lane power must `pause` on failure.
- No two devices may share a connection (`same_connection`):
  - the same serial port as `same_serial_port` compares;
  - USB box number, or two boxes without one;
  - OSRP uid;
  - or TCP host and port.

### Refuel points in the core

In `slotpilot-core` the lane's `RefuelPoint` (`StartFinish`, `Apart`, `Nowhere`) decides where a stop begins.

- `Race` tracks whether a car stands at its refuel point (`at_refuel_point`), also during a pause. A car that got there during one refuels after the resume.
- A stop in a refuel zone goes on across one pass at start/finish, which may lie inside the zone.
- A stop-and-go penalty is served at the same place (start/finish for lanes that refuel there or nowhere).

### Loading

- Missing `tracks/` or `races/` folders get default profiles on start.
- Invalid files are logged and skipped.

## Profile editing

Race control and administrators edit profiles in the browser; the service checks and writes them, and edits take effect in setup.

### API and storage

`profile_api.rs` serves `/api/tracks` and `/api/races`:

| Routes | Read | Write |
|---|---|---|
| `/api/races` (race profiles) | race control, administrators | race control, administrators |
| `/api/tracks` (track profiles) | race control, administrators | administrators |

It writes through `ProfileDir`:

- validated by the normal parser; a profile it refuses is `invalid_profile` with the rule it breaks as `detail` (the parser's English message, e.g. "laps must be at least 1"), which the editor shows after its own text (`profiles.invalid_because` in `apiErrorText`), as the form does not check every rule of a file;
- written atomically by `write_atomic` in the store's `atomic_file.rs`, which every file the service writes whole goes through, synced with its folder; what a crash leaves of it goes at a later start ([operations.md](operations.md#temporary-files-left-behind)).

Edits apply at once in setup, otherwise on the next return to setup (`App::change_profiles`, `apply_changed_profiles`).

### Default profiles

At the start `ProfileDir::create_defaults` gives `tracks/` and `races/` the default profiles only if a folder holds no `.json` file:

- A missing folder is written under a hidden name and renamed, so a crash never leaves it half made.
- The hidden `.tracks-*` and `.races-*` folders such a crash leaves are removed at the next start once `STALE_AFTER` old (`ProfileDir::remove_left_behind`).
- An empty folder, e.g. after such a crash in an older version, gets them file by file.
- The default race profiles finish the lap under way at the end of a time race (no `time_end` in them); those 0.3.0 created end with the metre lap and keep it, as profiles already there are never touched.

The loader skips hidden `.json` files and reports files whose name is no `is_safe_id` as problems instead of loading them.

### Track profile editor

The track profile editor is `ui/src/TrackProfileEditor.svelte` (its lanes tab in `TrackLanesTab.svelte`) on the profiles page `ui/src/ProfilesPage.svelte`, which lists, loads and saves the profiles; the form model is in `ui/src/lib/profiles/track.ts` and devices in `ui/src/lib/devices.ts`. The form model's devices and start lights are in `profiles/devices.ts`, what it shares with the race form in `profiles/shared.ts`; `profiles/index.ts` exports all of the folder's modules as one.

It has up to five tabs (`trackTabs`):

| Tab | Shown | Holds |
|---|---|---|
| general | always | name, grid, bouncing sensors, logo |
| devices | always | the devices |
| lanes | always | the lanes |
| buttons ("Buttons", "Taster") | only when a device has inputs for buttons (`takesButtons`: any but the simulator, an LED start light, a Control Unit and a Bepfe-Impulselektronik) or the main device is a Control Unit (`onControlUnit`) | the buttons at the track, chaos and start, a Control Unit's start key, and the hold time of start buttons |
| start lights | only with such a device, an LED start light or a light plugged into a Bepfe-Impulselektronik | the start lights |

A tab the track no longer has, e.g. after the last such device is removed, falls back to general.

The devices tab (`DevicesPanel.svelte`, `ui/src/lib/devicesPanel.ts`):

- A table of the devices with name, id, the kind with the connection below it (one column, so the table stays whole at 1280 px), main, on failure and, for the chosen track, the status dot. Each row has its settings, reading its pins ([Reading the pins](controllers.md#reading-the-pins)), Test and remove (not the last), which asks first (`confirmDelete`), unlike other rows of a form, as the device's start lights go with it and pins naming it need another device.
- The chosen device's settings below the table. Making a device with start lights at its outputs an LED start light asks first (`losesStartLights`, the `askKind` of `ControllerConnectionFields.svelte`), as its file keeps only the LEDs.
- Adding a device below (`canAddDevice`).
  - A new one is proposed to pause the run on failure, an LED start light only to warn (`addProposedDevice`, `proposedOnFailure`).
  - The latter also weighs what is wired to the device, but nothing is wired to a new device.
- Problems:
  - devices on the same connection;
  - lane power on a device that only warns;
  - a speed trap's or refuel zone's sensors on two devices.
- Warnings:
  - timing inputs on a Cockpit-XP USB-Box other than the main device (matched only to about ±30 ms);
  - input 12 of a Cockpit-XP USB-Box used for anything but chaos (its relay card with 12 inputs and 4 relays switches all relays off while that input is low), a start button included;
  - chaos inputs on a device that only warns;
  - a chaos button of a lane and the lane's power on different devices;
  - an input with several purposes, naming them (`profiles.occupancy.warning.input_shared`): it is allowed, but may be a slip.
- Each device's occupancy below it (`OccupancyPanel.svelte`, `ui/src/lib/occupancy.ts`): every pin the form wires, by device, with its number and name ([Pin names](controllers.md#pin-names)) and what it is for. Outputs used twice are flagged (`twice`), and so is a pin of the Raspberry Pi that is input and output; an input with several purposes is marked as allowed but worth a check (`shared`). An output that only lanes' power uses is no pin used twice: it is listed once as a relay the lanes share (`sharedRelay`, `purposeTexts`), and the editor's check (`wiringProblems` in `profiles/track.ts`) lets lanes share it as the parser does, at one level (`profiles.occupancy.problem.relay_levels`).

The lanes tab has one row per lane: tables for the settings, the wiring and, once a lane has any, its further sensors. The lane's heading stays in view when a table scrolls sideways.

The lanes tab has no buttons: they are all in the buttons tab.

With a Control Unit as the main device (`onControlUnit`) the lanes tab hides the wiring and says why, adds lanes up to `CARRERA_CU_LANES` (`maxLanes`) and timing points up to `CARRERA_CU_TIMING_POINTS` (`maxTimingPoints`), and offers only the refuel points and speed traps without inputs (`refuelKinds`, `speedTrapKinds`); `trackFileFrom` writes such a track's lanes without pins (what the form keeps of them is for switching back, and `trackPins` leaves it out of the checks and the occupancy) and its timing points as `{}`. The devices tab offers the Control Unit's kinds only to the main device and only once (`kindsFor`, `addableKinds`), the cable with the warning that only TTL levels may be connected, Bluetooth LE with its address and the search (`CarreraCuBleFields.svelte`); a Control Unit not the main device is a problem (`profiles.devices.problem.carrera_cu_main`). The form keeps a Bluetooth address (`ConnectionForm::address`) and a Control Unit's port.

#### A Bepfe-Impulselektronik in the editor

The device's settings have its relays and the start light plugged into it (`bepfeRelays`, `bepfeLight` of `ConnectionForm`). The editor offers the box only where it can be used and checks what the parser does:

- **Pins:** its pins have no level to choose (`hasLevels`, `pinHasLevel`), and lanes may share a relay whatever level the form keeps.
- **Refuel sensors and buttons:** the lists of these fields leave its pins out (`levels` of `devicePinOptions`), new ones start on another device (`buttonDevice`), and refuelling at a sensor is not offered where no other device could have one (`refuelKinds`). One wired to it all the same, e.g. after the device's kind was switched, is a problem (`profiles.problem.bepfe_refuel_sensor`, `bepfe_button`).
- **Start lights:** none can be added on its relays. Those a device had before it became a box stay in the form as a problem (`profiles.lights.problem.bepfe`) until they are removed. The light plugged into it is listed with its number (`TrackLight::own`), as it counts among all, but is set with the device.
- A tab that only the box would need shows once it holds something, so that buttons and lights in the way can be removed.
- **Warnings:** lanes with their sensor on it that refuel at start/finish, which cannot work there (`profiles.devices.warning.bepfe_refuel`, naming the refuel zone as the way), and timing inputs on it when it is not the main device, whose times count as of their arrival (`bepfe_timing`).

Two serial ports count as the same as the parser compares them (`plainPort` in `profiles/devices.ts`).

#### The buttons and start lights tabs

The buttons tab is one table of the form's `buttons` (`ButtonForm`: a pin, `action`, `switch` and `lane`, counting from 1 or `null`), each row "Button n" with its pin, level, action, kind and lane (`addButton`, `removeButton`), then the hold time (`startHoldS`, checked against the limits file's `start_button_hold_s_min`/`_max` and left out of the file at `_default`).

- A start button's kind and lane are not offered; what the form keeps of them is for switching back to chaos, and `buttonFile` writes a start button as a button of no lane.
- A ready button's kind is not offered (`buttonFile` writes it as a button); its lane is chosen among the lanes only, and a ready button without one is a problem (`profiles.problem.ready_lane`).
- With a Control Unit as the main device, the table begins with its start key (`TrackForm::startKey`, chaos or start (`KEY_ACTIONS`), never ready, not removable), written first in `buttons` (`buttonsFile`); `fileButtons` gives only the entries wired to inputs (`WiredButtonFile`).
- `trackFormFrom` reads the buttons through `fileButtons`, which turns the older fields of a file from before the one list into buttons as the parser does; the track test page (`ui/src/lib/wiring.ts`) reads them the same way.
- `removeLane` takes the removed lane's chaos and ready buttons with it and moves those of the lanes after it down by one.
- The occupancy names each button by its row (`button` purpose with `action` and `lane`: "Button 3: chaos, lane 2", "Button 4: start", "Button 5: ready, lane 1"). Start and ready buttons do not make a device pause the run when it fails (`proposedOnFailure`); chaos buttons do.

The start lights tab lists the lights of every device in one list (`StartLightsList.svelte`, `ui/src/lib/startLightList.ts`). Where several devices can carry lamps, the device of a new light is chosen.

- Each light has a type select (`LIGHT_TYPES` in `ui/src/lib/lamps.ts`) and shows the lamps of its type, `lampSlots(type)`: five-light start lights red 1 to 5, green, yellow; a traffic light red, yellow, green; a drag tree amber 1 to 3, green, red. `lampText` names them ("Red 2" of five-light start lights, just "Red" of a light with one red, "Amber 3"). `lampSlots` is held to the track schema's limits per type by `startLightList.test.ts`, so the form cannot make a light the parser refuses.
- `StartLightForm` (outputs) and `LedLightForm` (LEDs) hold `type`, five red and three amber slots, green and yellow. A light without a type in the file is `f1`.
- Only the lamps of the light's type are written (`startLightFile`, `ledLightFile`) and count for "at least one lamp" (`hasLamp`, `hasLed`); `type` is written only when it is not `f1`, so a five-light start light from before the types is written back as it was. Reds and ambers on outputs are written in order with empty ones left out; an LED light's reds and ambers without LEDs after the last with any are left out.
- Changing the type (`setLightType` in `startLightList.ts`, `withLightType`, `withLedType`) keeps the outputs or LEDs of the lamps the new type has (by colour and number: red 1, green, yellow) and empties the others. An LED light whose lamps were as spread (or had no LED) is spread anew as the new type's.
- "Yellow flashes" reads "The ambers flash" for a drag tree: they light up together during a pause.
- The occupancy (`trackPins` in `ui/src/lib/occupancy.ts`) lists the lamps of each light's type, the ambers as `light_amber`, and the one red of a traffic light or drag tree as `light_red` without a number; so an amber's output used twice is a problem in the editor as in the parser.

The list of profiles shows each profile's main device and how many others (`devicesSummary`).

### Race profile editor

The race profile editor is `ui/src/RaceProfileEditor.svelte` on the same page (its fuel, penalties and driver changes tabs in `RaceFuelTab.svelte`, `RacePenaltiesTab.svelte` and `RaceChangesTab.svelte`), with the form model `RaceForm` in `ui/src/lib/profiles/race.ts` (its fuel, tires, driving style and rain in `raceFuel.ts`, the chance of rain in `rainChance.ts`, its penalties, pit stops and driver changes in `racePenalties.ts`): `raceFormFrom(file)` fills the form, `raceProblems(form)` lists what keeps it from being saved, and `raceFileFrom(form)` writes the file that `api.createRace` or `api.updateRace` sends.

What a choice hides is not checked, yet the file is still parsed whole, so `raceFileFrom` writes what is hidden as the parser takes it: a knock-out race's `mode` (it has no length of its own) as a new race's, 10 laps or 5 minutes, if its field is empty or invalid; the knock-out's warning of the other kind of section (`warn_s` of sections in laps, `warn_laps` of sections in time) as its default if invalid.

It has nine tabs (`RACE_TABS`); the rules each sets are described in their sections:

| Tab | Label | Holds | Described in |
|---|---|---|---|
| `general` | **General** | name, scale, notice of bouncing sensors | [Sensor bounce](racing.md#sensor-bounce) |
| `race` | **Race** | format by laps, time or knock-out (`raceFormat`, `chooseRaceFormat`), finish, the end of a time race (`timeEnd`, `endsWithMetreLap`: finishing the lap or the metre lap, the latter hiding the finish; a new profile finishes the lap, as one read without `time_end` does), the clock of a time race, what a pause does and the running lap, lane off at the finish, ranking by distance or consistency, pursuit start | [Knock-out races](racing.md#knock-out-races), [Consistency races](racing.md#consistency-races), [Lane off at the finish](racing.md#lane-off-at-the-finish), [Pursuit races](racing.md#pursuit-races), [The metre lap](racing.md#the-metre-lap) |
| `practice` | **Practice & qualifying** | practice limit and ranking, qualifying format, length and lane | [What runs](racing.md#what-runs) |
| `meeting` | **Heats** | races in heats or a bracket: rotation, seeding, finalists, final | [Races in heats](racing.md#races-in-heats), [Tournament brackets](racing.md#tournament-brackets) |
| `fuel` | **Fuel, tires & pits** | fuel and tires, pit stop rules, driving style | [Pit stops](racing.md#pit-stops), [Tires and rain](racing.md#tires-and-rain), [Consumption by driving style](racing.md#consumption-by-driving-style) |
| `rain` | **Rain** | rain at random with the chance of rain by race length (`rainChances`), the warning, tires in the rain (change time, penalty for the wrong type), with and without tire wear | [Tires and rain](racing.md#tires-and-rain) |
| `lights` | **Start lights** | start mode per occasion, false starts, track power during the countdown, grace time after a pause | [Start modes in race profiles](#start-modes-in-race-profiles), [Start lights](racing.md#start-lights) |
| `penalties` | **Penalties** | the penalty catalogue and automatic penalties | [Penalties](racing.md#penalties) |
| `changes` | **Driver changes** | the change plan, procedure and rules of team lanes | [Change plan](drivers-cars-teams.md#change-plan), [Change rules](drivers-cars-teams.md#change-rules) |

While the chosen track's main device is a Carrera Control Unit (`onControlUnit(devices)` in `ui/src/lib/controller.ts`, from the status the editor gets), the editor hides what has no effect there and says why: the start lights tab's settings (`profiles.carrera_cu.lights_note`: its own lights count down at every start and resume, a false start counts down again), the pursuit start and lane off at the finish (`profiles.carrera_cu.power_note`, which also names the power cut of those knocked out). The form keeps them, for other tracks.

### Schemas

`schemas/*.schema.json` are hand-written. `crates/slotpilot-store/tests/schema.rs` keeps them in step with the parser, so change both together.

### Export and import

- Race profiles download as their file (in the browser, from the profile's JSON).
- Track profiles download through their export (see [Track logos](#track-logos)).
- Import goes through `POST /api/tracks/import` and `/api/races/import` (`{id, profile, replace}`).
  - The id comes from the file name.
  - Without `replace` an existing id gives `profile_exists`.
  - The UI treats the same id or the same name as a clash and replaces under the existing id.
  - The UUID follows [UUIDs](#uuids).
  - Files that are no profile of the kind are left out and named after the others went in, behind what the import did (`importError` in `lib/transfer.ts`).

### Track logos

A track profile's logo is a file beside it, `tracks/<id>.logo.<ext>`.

- The store's `TrackLogos` is the generic `Photos` keyed by `TrackLogo`, which checks the id with `is_safe_id`.
- It is stored and served as a driver's photo, so it is in backups with the profiles; the loader reads only `.json`.

Serving and changing it:

- `GET /api/tracks/{id}/logo` is public (in `PUBLIC_READS`); `PUT`/`DELETE` are for administrators.
- It shows as the one logo of race views ([views.md](views.md#the-logo)), and on printouts and certificates after the logo for printouts ([results.md](results.md#printouts)).
- Track profiles in answers carry `logo`: the address with `?v=<mtime>` and the percent-encoded id, or null. It is never in the file.
- Deleting a profile deletes its logo (`ProfileDir::delete`).
- `POST /api/tracks?logo_from=<id>` gives a copy the original's logo, read before the profiles are locked (the editor's copy action, `ui/src/lib/trackLogo.ts`).

Export and import:

- `GET /api/tracks/{id}/export.json` (race control) is the file with the logo embedded as `logo: {type, data}` (Base64, `to_export_json`), which the UI downloads for track profiles.
- The parser checks and drops it (`exported_logo` reads it).
- The import stores it processed as an upload, and replacing a profile with a file without one deletes its logo.
- A logo in an imported file is decoded, checked and scaled before `App::change_profiles` takes the session lock (`Kind::imported_logo`), and with the lock held only written (`Kind::set_logo`, `Photos::put`).
