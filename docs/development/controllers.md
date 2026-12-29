# Controllers

How the service connects to the devices of the track and what a controller can do, the LED start light, and the administrators' pages that test the wiring and manage OSRP devices. The connectors are the `slotpilot-cc-*` crates; the server's side is in `crates/slotpilot-server/src/` (`connector.rs`, `devices.rs`, `clock_sync.rs`, `diag_api.rs`, `connector_test.rs`, `controller_api.rs`, `osrp_devices.rs`, `firmware.rs`), the pages in `ui/src/`.

Sections:

- [Overview](#overview)
- [Controller connection](#controller-connection): links, OSRP over the network and Bluetooth LE, the session's devices, clock matching, lost devices, device status, when a run may start
- [What a controller can do](#what-a-controller-can-do): controller info, pin names, pins remembered, pin fields in the editor
- [LED start light](#led-start-light)
- [Carrera Digital Control Unit](#carrera-digital-control-unit): transports, polling, clock, start lights and key, fuel, what the service does with it (profile, status, start key, timer reset and mask, search, connector test), the fake, what is not tried
- [Bepfe-Impulselektronik](#bepfe-impulselektronik): modules, wiring, relays, start light, losing the box, notices, what the service does with it, what is not tried
- [Testing the wiring](#testing-the-wiring): track test, connector test and the fields they share
- [OSRP devices page](#osrp-devices-page): list, device page, API, settings, restart, name, firmware, devices found

## Overview

A track profile lists the devices the track is wired to.

- The server's `connector.rs` turns each into a `Link`, kept by a thread of its own that opens the device (simulator, Cockpit-XP controller, OSRP device over serial, TCP or Bluetooth LE, the Raspberry Pi's own pins, an LED start light, a Carrera Digital Control Unit on its cable or over Bluetooth LE, or a Bepfe-Impulselektronik) and reads its events.
- Each connected controller is attached to the session's `DeviceGroup`, which makes the main device's clock the race clock and matches every other device's clock to it.
- A controller describes itself (`ControllerInfo`, `Features`), and the service remembers each device's pins for the track profile editor.
- Administrators test the wiring of the chosen track profile and single connectors on two diagnostics pages (`diag_api.rs`, `connector_test.rs`).
- They manage OSRP devices (settings, name, restart, firmware) on the OSRP devices page (`controller_api.rs`, `osrp_devices.rs`).

## Controller connection

The service keeps one connection per device of the chosen track profile, opens it again after failures, and pauses a run when a device it cannot do without is lost.

### Links and their threads

`connector.rs` turns every device of the chosen track profile into what is wanted (`wanted_devices`, handed by `Links::want` to each device's `Link` with its id):

- simulator;
- or hardware (`Wanted::Hardware`) with a `Device` (the serial port or the USB box number, or the OSRP device's port or network target) and `WiringConfig`.

`hardware_opener` opens each. Each opener tells the controller its transport (`set_transport`), as a firmware update goes over `serial` only.

`Links` holds a `Link` per device of the chosen track profile (before one is wanted the simulator stands in as the main device, `devices::stand_in`).

Each is kept by a thread of its own started in `main.rs` (`connector::run`, thread `controller-<id>`, its own opener, the controller log shared with each line marked `[<id>]`). The thread:

- opens it;
- reads its events;
- and opens it again when another one is wanted (a track changed in setup) or every few seconds after a failure or a lost connection (`RETRY` 3 s; for a device over TCP counted from the attempt's beginning with a pause of at least 0.5 s, `pause_after`, since an attempt at a device that is gone waits up to 3 s itself).

`match_devices` (`devices.rs`) decides how the devices of one track go on for the next:

- the same id and connection stay;
- the same connection under another id is only renamed (no new session);
- the same id with another connection connects anew;
- the rest are new or stopped (an OSRP device left with `BYE`);
- a main device left over goes on as the new main device.

The simulator is always there and is used whenever wanted.

### OSRP over the network

`osrp_net.rs` (`OsrpNetwork`) connects over TCP and looks for devices by mDNS, started the first time a device by uid or the list of devices found is wanted, and checks that the device found has the uid asked for.

### OSRP over Bluetooth LE

`osrp_ble.rs` (`OsrpBluetooth`) connects over Bluetooth LE through the crate's `Bluetooth`, opening the radio only once a device is wanted.

- It uses `Search::Everywhere` on connecting and `Search::Remembered` (no scan) to go on after a break.
- Scans are gated by `App::in_setup` so none runs during a run (`set_scan_allowed` in `main.rs`).
- It also runs the search for devices nearby that pages start.

Errors:

- a device refusing the subscription is `not_paired`;
- one not reached `not_in_range`;
- no adapter `bluetooth_unavailable`.

### OSRP connection

A device answering `HELLO` with `session=` runs a firmware of an older OSRP (`OpenError::OldFirmware`, the error `old_firmware`, `Link::old_firmware`) and is never configured.

The OSRP connection (`osrp::start` with `Options`: the uid expected, `Reopen` to reach the device again, `Timing`, the transport) bridges breaks itself, so the race notices nothing ([architecture.md](architecture.md#the-device-thread-devicers)).

- It configures the device anew only when the device's `cfg` id differs (SlotPilot's ids are `sp-` and 16 hex digits, `osrp::cfg::is_ours`), also after a crash of the service.
- An orderly stop or restart says `BYE`, which switches the outputs off and ends the configuration, so the device is configured anew.

A configuration found that is not the track profile's is replaced and reported in the status's `found_config` (`LinkStatus::found_config`, `OsrpController::found_cfg`):

- `foreign` for another program's;
- `other_wiring` for SlotPilot's of other wiring.

It is shown in race control and the track test (`configNotice` in `ui/src/lib/deviceStatus.ts`).

`App::publish` hands the chosen track profile to `Links::want`, which gives each device's `Link` its wiring (`Wanted::Hardware` with the device's `WiringConfig`).

Each device's `WiringConfig` gets the buttons of the profile's one list (`buttons`, [profiles.md](profiles.md#buttons)) on that device, apart by what they do: the chaos buttons and switches with their lane, if any (`chaos_buttons`, `ChaosButton` with `lane` and `switch`), the start buttons in the profile's order (`start_buttons`; the device's `n`-th start button is button `n - 1` of its events) with the hold time (`start_hold`), and the ready buttons with their lane (`ready_buttons`, `ReadyButton`):

- The shared tracker of `slotpilot-cc-wiring` times a hold on the controller clock (`Tracker::start_buttons`, `StartHold`): `InputEvent::StartPressed` once the button has been active for the hold time, at the time it reached it, then nothing until it is released. One active at the first sample, or whose level is unknown after lost events, begins its hold anew. It needs samples while nothing changes, as every wired connector sends them (polls, OSRP's ticks at least every 250 ms, the Raspberry Pi's reads at least every 50 ms), so a hold fires within that time after it is complete.
- `track_event` makes it `TrackEvent::StartButton { button }`.
- The Cockpit-XP connectors and the Raspberry Pi's pins read a start button like any input (the Pi with the buttons' debounce); an OSRP device sets it up as a plain `CFG IN` without `chaos=`, so the device never switches its outputs off for it (`cfg::plan`).
- The simulator presses one with `Simulator::start_button`.

A ready button is reported once per press, with no hold time: a short tap at the driver's stand must count, and OSRP reports levels only on a change and at its ticks, so a hold shorter than a tick could be missed. Since a press toggles the lane, a bounce must never count twice:

- The tracker (`Tracker::ready_buttons`, `ReadyLatch`) gives `InputEvent::ReadyPressed` on the edge to active, at the sample's time, only if the button had been released for at least `READY_RELEASE` (50 ms) before; a bounce shorter than that is part of the same press. One active at the first sample, or whose level is unknown after lost events, counts only after it was released.
- `track_event` makes it `TrackEvent::Ready { lane }`, with the button's lane from the configuration.
- The connectors read it like a start button: the Cockpit-XP connectors like any input, the Raspberry Pi's pins with the buttons' debounce, an OSRP device as a plain `CFG IN` without `chaos=` with the buttons' debounce.
- The simulator presses one with `Simulator::ready(lane)`.

#### Inputs with several purposes

An input may have several roles, of one lane or several, buttons included ([profiles.md](profiles.md#checks-of-the-parser)). The `WiringConfig` lists it once per role, and the tracker reports a change once for each (`Tracker::sample`), each by its own active level.

- **Order.** What ends at start/finish comes before the pass, as it belongs to the lap the pass completes: `RefuelExit` of a zone, the lane's last timing point, a speed trap. All else (`RefuelEnter`, other timing points) comes after it, at the same time. So a stop that ends with the finishing pass still counts and still serves a stop-and-go.
- **A zone with one input for entry and exit** is a refuel sensor for the tracker: the car is in it while it stands there. A Bepfe-Impulselektronik only reports passes, so such a zone never holds a car there.
- **A ready button listed twice for one lane** counts once, or the second would take the ready back.
- **A chaos button or switch of several lanes** gives one `TrackEvent::Chaos` or `ChaosSwitch` with all of them (`chaos_input` in `tracker.rs`): the entries with the same input, level and kind are one, and only the first of them gives the event. What a press then does is in [racing.md](racing.md#chaos-buttons). Listed for a lane and also without one, it counts for the lane. A button and a switch on one input stay two.
- **A chaos button that is a start button too** pauses when pressed and, held for the hold time, resumes.

A device that sets its pins up gets one setup per pin, merged from the roles (`cfg::plan` for OSRP, `Plan::new` for the Raspberry Pi):

- the debounce is a sensor's if one of the roles is a sensor, as a button's 20 ms would lose passes;
- the pull is that of the first role, in the order sensors, chaos, start and ready buttons, for roles active at different levels;
- an OSRP pin is a chaos input (`chaos=`) if one of the roles is chaos, at that role's level: the device then switches the lanes' relays off by itself, also when a car on a sensor sharing the pin makes it active.

After lost edges the Raspberry Pi's connector knows that a car is on a sensor but not since when: that makes no pass, but a refuel point on the same input is still reached or left (`Tracker::untimed`), or the stop would go on while the car drives.

The `Link` also keeps the connected OSRP device's `OsrpController` for the OSRP devices page (`Opened::osrp`, `Link::osrp`).

- It is kept only while connected, held weakly and forgotten as soon as something else is wanted or a connector test runs.
- The connection thread then closes it (`OsrpController::close`, [architecture.md](architecture.md#the-device-thread-devicers)).
- `Link::suspend` lets that page take the device apart from the race for a restart, and `Link::suspend_for_update` for a firmware update (the race's connection says `BYE` and comes back afterwards). Its state is `testing` meanwhile, or `updating` for an update, which race control shows as an update running, not as a device missing.

### The session's devices

Each new controller is attached as the device it was opened for (`Session::attach_device` into the session's `DeviceGroup`, `devices.rs`) and gets the track power again. Until then every connector keeps its relays off (the Cockpit-XP connectors' `Shared::new` too), so a connection made during a pause without power switches nothing on. The `DeviceGroup` in short:

- the track's devices by their profile ids;
- the main one's clock is the race clock (`DeviceGroup::now`);
- the others' events are put on it by a `ClockMap`:
  - `Own` for the main device;
  - `Synced` through both clock fits (the device's to host time, the main device's back);
  - `Arrival` (as of their arrival on the main clock) until synced, or for good (`unsynced`) when it or the main device gave no sample within 5 s;
- power, drive and lights go to every device, each switching what is wired to it;
- power by the one rule for relays several lanes share (`relay_power` of the store's `profile/wiring.rs`, kept per lane by `set_track`): such a relay is on while any of its lanes should have power and off only once none should, so every connector is told the same for each lane of a relay and just switches it; pause and chaos switch every lane off and so every relay;
- `features` is the union of all devices', start lights of its own only from the main device;
- `set_track` when another track is chosen, following `match_devices` as the links do;
- `detach` while a connector test has a device other than the main one;
- a device the chosen track lacks is not taken;
- for the main device a `ClockShift` so the race clock goes on.

A timing point earlier than the lane's last start/finish mark (reported late by another device) is not counted and logged `out_of_order`; there is no reorder buffer.

### Clock matching

Every member, the main device too, has a `ClockSync` (`clock_sync.rs`):

- the narrowest sample per second over 32 s, the narrowest of all the anchor;
- drift by weighted least squares;
- accuracy: half the anchor's round trip plus the largest residual plus 100 ppm × the age of the newest sample, published as the worst of 10 s;
- synced after 3 s with samples;
- round trips over 250 ms ignored;
- reset when the device clock goes back and on every attach.

It is fed every 250 ms by a task in `main.rs` (`App::sync_clocks`, also in setup; the status sent when what it shows changes).

### Lost devices

Events and losses go to the session by device (`Session::device_event`, `Session::device_lost`; `track_event` and `connection_lost` for the main device).

- A lost main device or one whose `on_failure` is `pause` pauses what runs (`connection_lost` announcement), at the controller time last seen.
- A `warn` device's loss is only logged (run log and journal naming the device).
- A lost device's chaos switches stay on, holding the start, until it is back.
- A break that the connector bridges is not a lost connection (see [Interrupted connections](#interrupted-connections)).

No device switches off on its own when its connection is lost:

- a Cockpit-XP relay board keeps its relays as they were (a known limit);
- so does an OSRP device until a chaos input wired to it fires;
- nor have the Raspberry Pi's own pins, which keep their levels past the process (the kernel of Raspberry Pi OS):
  - their connector switches its outputs off whenever it ends, also on a panic;
  - and `slotpilot_cc_rpigpio::make_safe` does so before the process exits or replaces itself (`shutdown::perform`, `SafePins` in `main.rs`);
  - but after a kill or a hang the track power may stay on.

### Interrupted connections

Some connectors reach their device again themselves after a break, before the connection counts as lost: OSRP (cable, network and Bluetooth LE; the device keeps the events and hands them over) and the Carrera Control Unit over Bluetooth LE (which does not promise to keep passes). While they do, `Controller::interruption` says since when, and whether the events are kept (`events_kept`); connectors that end the connection at the first break keep the default, `None`. An OSRP break ends once the events are handed over.

- `connector::run` looks at it between events. `BreakWatch` decides what race control is told:
  - a break only once it has lasted `SHOW_BREAK_AFTER` 0.5 s since it was noticed, so one healed at once (a port closed and opened again) never shows;
  - once shown, for at least `SHOW_BREAK_FOR` 1 s, so it does not flash up.
- The link's state stays `connected`, and the status's device gets `interruption` with `passes_follow`: whether passes of the break are added with their times, which needs a device that keeps them, has timing inputs and has its clock matched.
- It is gone with any change of the link's state: a lost connection, a connector test, a firmware update, another track.
- During a run, `Session::device_interrupted` logs `connection_interrupted` when it shows and `connection_restored` when the device is back. The run goes on, and nothing is announced: no speech, no sound, nothing in the race views.
- Not back in time, the connection is lost as above.

### Device status in the UI

The status's `devices` has a `DeviceDto` per device:

- kind, port or box number, network `address` and `uid` (the one found once connected if the profile names none);
- `interruption` while a break is bridged ([Interrupted connections](#interrupted-connections)): race control sees a notice and a yellow dot (`interrupted` in `ui/src/lib/deviceStatus.ts`, `controllerNotice`), not the red of a failure;
- `power_bypassed`, only there when true: the track has power past the device's relays, so a pause or chaos cannot stop the cars (a [Bepfe-Impulselektronik](#bepfe-impulselektronik) whose bridge is on; `LinkStatus::power_bypassed`, asked of the controller on every round of `connector::run`). Race control shows a warning for each such device, in setup and during a run (`powerBypassNotices` in `ui/src/lib/deviceStatus.ts`), and the track test beside the device's state;
- `state`, error code (`wiring` for a wiring refused), the system's own words;
- `start_lights`: its start lights in the track profile's order (`DeviceStartLightDto`), each with its `type` (`f1`, `traffic_light`, `drag_tree`) and the `lamps` wired (`LampDto`, `red_1` to `red_5`, `green`, `yellow`, `amber_1` to `amber_3`, in this order; an output each, or an LED lamp with cells; `start_light` in `devices.rs`), for hints which light shows a start mode, since race control cannot read track profiles. The track profile keeps every output in its device's range and every LED in its shape, so a lamp listed is one the device can light;
- `access` when the service may not open the device:
  - on Linux a serial port while the service's user is not in the port's group (`dialout`, `uucp` on Arch). `port_failure` in `connector.rs` tells it from `port`, the port missing or busy, for the Cockpit-XP Arduino Due, an OSRP device and an LED start light;
  - or a USB box without the udev rule in the handbook's hardware page, `docs/user/src/operations/hardware.md`.

  The UI's text names both remedies, since the connector test's log does not know the device's kind.

Race control shows them:

- as a dot each (the global `.status-dot` with `data-level` ok, warn, error or off, `deviceLevel`/`deviceLabel` in `ui/src/lib/deviceStatus.ts`; clicking one shows its state);
- and a notice per device not connected (`controllerNotice` in `ui/src/lib/controller.ts`, with the device's name when there are several, its place left out when the status has none).

Clocks and missing devices:

- Race control and the track test show each device's clock state and accuracy and warn above ±5 ms, or of a clock being matched or not matched (`clockIssue`, `clockNotices`, `ACCURACY_WARN_MS`).
- A device still matching its clock is named among those the start waits for.
- Race control names the devices a run cannot start without and warns of `warn` devices it goes on without (`missingDevices`, `missingDevicesNotices`, also the start button's tooltip; the state badge then says not connected).

### When a run may start

Start and resume are refused (`not_connected`, `App::devices_ready`):

- unless the main device, every `pause` device and every device refused for its wiring is connected and not under a connector test;
- while a connected device with timing inputs (`has_timing_inputs`) is `syncing` (`unsynced` never holds a start).

Simulated passes, chaos buttons, start buttons and ready buttons are refused (`not_simulated`) unless the simulator is the main device.

### Tests

Tests use the fake Cockpit-XP controller from `slotpilot-cc-cockpitxp` (`due::fake`, feature `fake`; the USB box has `usbbox::fake`; `connector::tests::fake_cockpitxp_due_opener` and `fake_cockpitxp_usb_box_opener`; `fake_osrp_opener` and `fake_led_opener` hand out the fakes of `slotpilot-cc-osrp` and `slotpilot-cc-adalight`; `connects_a_control_unit_on_its_cable` opens the fake Control Unit of `slotpilot-cc-carrera-cu`, and `app/tests/control_unit.rs` runs races on it end to end through the service: its countdown, false starts, pauses, the start key, fuel, pit stops, masks, the timer reset and sectors).

## What a controller can do

A controller describes itself so the service knows which pins it has and what it can switch, and so the UI can name the pins.

### Controller info and features

`Controller::info` gives `ControllerInfo` (firmware, inputs, outputs, the device's own id and the pins it names, `PinName`: number, label such as `DI1`, input, output, and `output_label` where output n is another line than input n) and its `Features` (lane power, start light lamps, timing points, refuel points, chaos).

- The Cockpit-XP connectors:
  - take the features from their wiring (`WiringConfig::features`);
  - list their pins numbered from 1, inputs and outputs each (input up to the inputs and output up to the outputs their variant reports: USB box 8/8, 16/0, 12/4 or 0/16, Due 32/15 or 47/0, the 47 being the numbers 1 to 48 without 27, where nothing is connected: `Board::has_input`);
  - name them as follows: the Due's by the Arduino pin (`due/pins.rs`, after the Cockpit-XP wiki), the input in `label` and the output in `output_label`; the USB box's not at all (empty labels);
  - are told apart by their id where they are connected: `cockpitxp-usb-box:<box number>`, 1 for a box that knows none; `cockpitxp-due:<port>`, given when opened by port (`due::open`/`due::start_at`), none from `due::start`.
- The simulator has every feature.
- An OSRP device gives its uid and the pins of `PINS`.
- The Raspberry Pi's own pins are `rpi-gpio`, labelled `GPIO4`.

The snapshot's `track.power_relays` and `track.chaos_buttons` follow them, and the track test page lists them (`info` in the diagnostics).

### Describing a device before it is connected

A `Controller` exists only once connected with a wiring that fits. `Describe` (`crates/slotpilot-cc/src/describe.rs`) is for a device that is not: a connector implements it for a value that says where the device is, and `describe` gives the `ControllerInfo` a connection would, without features, as those depend on the wiring. `can_describe` says without I/O whether a connector supports it; both defaults say no, so a connector that cannot, or that knows nothing of it, stays valid. The trait's docs have the rules: nothing is configured, no output set, no lasting mode switched, the port or link is free again when it returns, also with an error, and it returns in bounded time. A `DescribeError` has a `DescribeErrorKind`, which the service turns into its own error codes, and the cause in the system's words.

Each connector has a type `Unconnected` for it:

- The Cockpit-XP Arduino Due (`due::Unconnected`) opens the port as when connecting and only asks what the board is (`identify`, shared with `start`). The board restarts when its port opens, so it waits as long as a connection does; what its outputs do meanwhile is up to the board.
- The Cockpit-XP USB-Box (`usbbox::Unconnected`): its kind tells its inputs and outputs (`identify_known`, shared with `start`).
- An OSRP device over serial, TCP or Bluetooth LE (`osrp::Unconnected`) is connected to with `manage`, so without a configuration, `START` or `OUT`. The configuration in force and the outputs stay as they are; `BYE` is said only to a device without a configuration. It returns once the connection's thread has let go of the stream.
- The simulator, the LED start light and the Control Unit have no pins, those of the Raspberry Pi and the Bepfe-Impulselektronik are always the same: they keep the defaults.

`describe.rs` in the server makes the `Unconnected` of each kind of device (`hardware_describer`, its bytes going to the controller log) and maps the errors (`ReadError`). `readable_kinds` asks every connector whether it can describe, so a further one needs no list; see [Reading the pins](#reading-the-pins).

### Pin names

Track profiles keep pin numbers; names are only shown. The track test and the connector test show the pins a controller names (only those, with their names; `pinCells`, `pinText` in `ui/src/lib/wiring.ts`).

Every place asks for the name of an input or of an output (`pinLabel`, `knownPinLabel` in `ui/src/lib/pinNames.ts`), since on the Cockpit-XP Arduino Due the two differ: `output_label`, which the API and the remembered pins leave out where `label` names both.

A Due never connected, or last by a version that kept no names, shows those of the inputs both variants share. The UI has them from `schemas/slotpilot.cockpitxp-due-pins.json`, made from the connector's table by the test `the_pins_file_is_up_to_date`; after a change there: `UPDATE_PINS=1 cargo test -p slotpilot-cc-cockpitxp the_pins_file`.

### Pins remembered per device

The service keeps each device's pins by its id when it connects, for the chosen track or in the connector test, and when its pins are read without connecting it ([Reading the pins](#reading-the-pins)) (`App::remember_pins`, `device_pins.rs` in the store, with the track profile and its device that last used it, `track_device_pins`). So the track profile editor names the pins typed and flags numbers the device lacks even while it is away.

The editor asks `GET /api/diagnostics/pins?device=<id>|track=<id>[&device=<profile device id>]|port=<port>[&track=…&device=…]` (administrators) per device of the form (`pinQueries`/`pinsQuery`): an OSRP device's uid, `cockpitxp-due:<port>` or `cockpitxp-usb-box:<number>` from the device's fields, an OSRP device on a serial port by `port=<port>`, else, for the main device only, the saved track. It asks again whenever the form opens or its browser tab is shown again. (`PinHint.svelte`, `pinHint`: the name, for a Due among several devices with the number, `3 · D8`; nothing beside a pin without a name; for a name typed while an OSRP device's pins are unknown, what to do.)

A track profile names an OSRP device on a serial port by the port alone. So the service also keeps which device it saw on which port when it connects there: for the chosen track, in the connector test and on the OSRP devices page (`App::remember_osrp_device`, `remember_port`; the setting `serial_port_devices` in the store, the latest 64). `port_devices.rs` in the server finds the device on a port:

- `/dev/ttyACM0` and its links in `/dev/serial/by-id` are one port; the names are kept, so a link still tells the device while it is unplugged.
- While a USB device is plugged in there, it must fit: a serial number that is the uid of a known device (as some boards have it), the same USB ids and serial number as when seen on this port, or a serial number seen on another port with one OSRP device only.
- While nothing is plugged in, the device last seen on the port counts.
- With another USB device plugged in, none is given. Boards without a USB serial number, or that share one, cannot be told apart.
- For a port no device was seen on, the device that the saved track profile's device connected to last counts, if it is saved with this port.

A wired pin in range the device lacked for its use is a warning (`Problem.warning`, `profiles.occupancy.warning.input_missing`/`output_missing` with the device's name and when it was last seen; `trackProblems(form, seen)`, `SeenDevicePins` by device id).

- It is listed at once below the form in `ul.warning`.
- It does not keep the profile from being saved (only `blocking` problems do).
- The field is marked red as well, since the device may have changed since.
- Connecting still checks the wiring strictly.

A device's settings on the devices tab say how many inputs and outputs a Cockpit-XP controller had when last seen.

### Pin fields in the editor

Every pin field of the editor is a device · pin combo box (`ui/src/DevicePinInput.svelte`):

- typed as `Due · 3`, `Due · D8` or as the list shows it, a pin alone staying on the field's device;
- the list holding every device's pins (`devicePinOptions`, `devicePinFromText`, `devicePinFieldText`), by name, those of a Cockpit-XP Arduino Due by number and name (`Due · 3 · D8`; the field then shows `Due · D8`);
- with a single device it is the plain pin field.

It is built on `ui/src/PinInput.svelte` and `ComboBox.svelte` (logic in `ui/src/lib/pinChoice.ts`).

Its list (`pinOptions`) offers:

- an OSRP device's known pins of the field's direction as number and name (`4 · DI1`);
- a Cockpit-XP controller's numbers as last seen (else 1 to the limit), the Due's with their names (`3 · D8`);
- the Raspberry Pi's pins always (`ui/src/lib/rpiGpio.ts`, also their second jobs, each a warning `profiles.devices.warning.gpio_*`);
- no list for an OSRP device whose pins are unknown.

Typing narrows it by number prefix or name (`matchingPins`), and a number or a pin name (any case) may be typed (`pinFromText`; a plain number is always the number the profile keeps, never the digits of a name). The form keeps the number, `NaN` for text that names no pin (flagged beside the field and reported as `profiles.problem.pin_name`).

## LED start light

An LED strip or matrix can show the start lights, driven as a device of its own.

### Device and profile

It is a device of the kind `adalight` (`ControllerChoice::Adalight`: `port`, `baud` default 115200, `switch_wled`) with exactly one start light, which no other device may have. The start light is of the kind `leds` (`StartLight::Leds` in the store):

- `LedShape` strip or matrix;
- at most `MAX_LEDS` (1024) LEDs;
- the lamps' LEDs;
- its `type` and, for a drag tree, the LEDs of its `ambers`, as for every start light (see [Start lights](profiles.md#start-lights));
- `brightness`;
- `yellow_blinks`.

It has no pins and no clock, so:

- it is never the main device;
- its clock is `DeviceClock::None` in the status (nothing waits for one; `clock_ms` is null in the diagnostics);
- the connector test does not take it.

### LED order

The profile numbers LEDs as they are seen from the front, row by row from the top left.

- `LedShape::wired_cells` gives the order they are wired in, which `led_light` in the server's `connector.rs` puts into the wiring (`WiringConfig::led_light`) with the reds, green, yellow and ambers of each LED (`LedLamps`) and the light's type (`LedLight::light_type`).
- The picture (`picture.rs` in `slotpilot-cc-adalight`) lights each LED by the `Lamps` of that type, red before yellow or amber before green; the ambers are the same amber as the yellow.
- `Lamp` (`Red(n)`, `Green`, `Yellow`, `Amber(n)`) lights one lamp alone.

### Testing a lamp

A lamp is lit alone with `POST /api/diagnostics/track/lights` (`App::test_lamp`, only in setup, `can_test_lamps`; a start ends it), offered by the track test page. `LampDto` (schema `Lamp`) names the lamps:

- `red_1` to `red_5` (a traffic light's or a drag tree's one red is `red_1`);
- `green`, `yellow`;
- a drag tree's ambers `amber_1` to `amber_3` from the top (`Lamp::Amber(n)`).

A lamp the light does not have leaves it dark. The track test page offers a button per lamp of the light's type (`testLamps` in `ui/src/lib/startLightList.ts`):

- five-light start lights: red 1 to 5, green and yellow;
- a traffic light: red, yellow and green;
- a drag tree: amber 1 to 3, green and red.

### UI and log

- `ui/src/LedLightFields.svelte` in the start lights tab, logic in `ui/src/lib/ledLight.ts` (its limits held to the track schema by its test). The lamps offered are those of the light's type; `distributedLamps(size, type)` spreads them along the longer side: five-light start lights' five reds on five areas with green and yellow on all LEDs, a traffic light's red, yellow and green on three areas, a drag tree's ambers 1 to 3, green and red on five.
- Port, speed and `switch_wled` in `DevicesPanel.svelte`; a device added proposes `warn` on failure.
- The controller log leaves out pictures sent again unchanged (`without_repeats`).

## Carrera Digital Control Unit

`slotpilot-cc-carrera-cu` connects the Control Unit of Carrera Digital 124/132 (the "CU", 30352) as the track's main device. It reports passes stamped with its own clock, its start lights and keys, and keeps the cars' fuel itself. Its lanes are its cars 1 to 6 (`LANES`); the ghost car (7) and the pace car (8) are left out. It has no pins and no relays: it stops every car at once (feature `halts`) and runs start lights of its own (`own_start_lights`). Each car's speed, brake and fuel tank are never set by the service.

The protocol was learnt from public descriptions of it, not from a Control Unit: the community's documentation of the PC unit protocol, the MIT-licensed `carreralib` and the Apache-2.0 `openlap`. Test vectors come from them; the code is SlotPilot's own.

### Transports

- **Serial cable** (`serial`, `carrera_cu_serial` with a `port`): a USB to TTL serial adapter at the Control Unit's PC unit socket, 19200 baud 8N1, opened with `serial::open` of `slotpilot-cc-wiring` with DTR raised (as Linux and most serial libraries do anyway; the Control Unit is not known to use either line). The socket carries 5 V logic: an RS-232 adapter, or a plug turned the wrong way, can destroy the Control Unit, which the handbook must say once the kind is offered. Requests go out as `"` + frame + `$` at once; answers end with `$`, a command the Control Unit does not know is `#` (`link::SerialLink`). Told apart by `carrera-cu:<port>`.
- **Bluetooth LE** (`ble`, `carrera_cu_ble` with an optional `address`) through Carrera AppConnect (30369) at the same socket: the peripheral `Control_Unit`, service `39df7777-b1b4-b90b-57f1-7144ae4e4a6a`, the host writing each request (the frame alone) to `…8888…` without response and hearing each answer as one notification of `…9999…`. Answers to `?` and `0` come with `$` and, as most hosts saw them, without their letter, which `codec::ble_frame` puts back (one with it is taken too); commands are acknowledged by their letter alone. No pairing. AppConnect takes one connection at a time. `ble::Bluetooth` finds a Control Unit by its address (on macOS the system's id), else the first one: the one reached last, those the system knows, then a scan (by name or service, never during a run: `CuBluetooth::set_scan_allowed` in `main.rs`, the server's `carrera_cu.rs`). `ble::BleLink` waits 150 ms after connecting (the first request is often lost otherwise) and bridges a break itself, as the OSRP connector does: the next request reaches the peripheral remembered again within 4 s, without a scan; then the mask is sent again. Told apart by `carrera-cu-ble:<address>`. `ble::btle` is `btleplug` on a runtime of its own (`carrera-cu-ble`).

### Polling

The Control Unit only answers, so `poll.rs` keeps one request open on a thread of its own (`carrera-cu`): a command waiting (`CuController::set_mask`, `reset_timer`, `program`, `press`), else a press of the start key the `Starter` wants, else a poll `?`, which gives the oldest pass it holds, else its status. An answer or a second without one (`Timing::answer`) lets the next go; three requests in a row without an answer end the connection (`Ended::NoAnswer`), as does a failing port. Then the thread lets go of the port, notes why it ended (`CuController::ended`) and only then ends the event stream, so the service, which asks for the reason once the events end, always finds one. An answer with a wrong checksum counts as none; one to an earlier request that comes late is still read for what it says. Opening asks the version (`0`) up to three times, so a port where no Control Unit answers fails with `no_answer`, and clears the mask another program left.

- `codec.rs`: the frames, without I/O. Each character carries four bits (`'0' + value`), a byte is two of them, low nibble first; the timer is 32 bits of milliseconds. The status is 16 or 18 characters (newer firmware adds two of unknown meaning), parsed by its length.
- A pass of car 1 to 6 at sensor group 1 (the finish line) is a `Pass` and a `Leave` at once on lane 0 to 5; at group 2 or 3 (a check lane's timing points) a `Sector` 1 or 2. The Control Unit may hand out the same pass twice: one with the same car, group and time as the last of that car and group is dropped.

### The clock

The Control Unit cannot be asked for the time: only passes carry it. `clock.rs` (`CuClock`) is the host's time since the connection until the first pass, which is put at the time it arrived; every later pass at its distance from it on the Control Unit's timer, so lap times are the Control Unit's own. `now` runs on from the latest pass with the host's time and never goes back. The timer's jumps are smoothed over: a reset the service sent (`=`) puts 0 at the time it was sent; a wrap after 49.7 days goes on seamlessly; any other jump back of more than a second (a restart) starts again from the pass's arrival; a pass more than 2 s ahead of the clock (one from before a reset that came late) is put at its arrival. There are no clock samples, so the Control Unit can only be the main device.

### Start lights and the start key

The status's start lights (`lights.rs`): 0 the cars drive, 1 the start key was pressed (every car stops, all five reds on; also the race interruption), 2 to 6 the countdown with 1 to 5 reds, a step a second on its own, 7 out, then 0; 8 then 9 a false start. `Lamps` turns the changes into `StartLights { red }` (2 to 6), `LightsOut` (7, or 0 straight after the countdown) and `FalseStart { lane: None }`, as the Control Unit does not say which car moved.

`set_drive` tells the `Starter` what the service wants; it presses the start key (`T2`) until the status shows it:

- `Countdown`: twice from 0 (to 1, then to the countdown), once from 1; nothing more once a countdown ran. A countdown under way when it is wanted (2 to 6, one begun at the track) needs no press; lights just gone out (7) do not count, so a countdown wanted then is a new one. A false start (8, 9) ends the countdown: one still wanted is pressed again, back to 1 and on to a new countdown.
- `Halted` (a pause): once while the cars drive; once during a countdown, which is taken to go back to 1.
- `Free`: cars this connection halted are released with a countdown, the only way back to 0 known for sure; cars halted by the key at the track stay halted.

A change of the start lights that a press makes (0 to 1, 1 to 2, a countdown or a false start back to 1) without one of its own is the start key pressed at the track: `TrackEvent::Key { key: Start }`. A press waits up to 3 s to show (the Control Unit takes the key late while it sends data words to the cars). Every change of the start lights to a value other than 0 clears the mask, so it is sent again.

### Fuel and the pit lane

The status gives the fuel mode switch (OFF, ON, REAL; the host cannot set it), whether a pit lane adapter is connected, each car's fuel (0 to 15; every level is 0 without an adapter, absent cars may show 14) and which cars are in the pit lane and may refuel. They come as `TrackEvent::FuelMode { mode, pit_lane }` (once it stood 250 ms, as switching passes through the other positions), `Fuel { lane, level }` and `PitLane { lane, in_pit }`, when they change and once at first. `CuController::state` gives the latest status and the version.

### What the service does with it

The track profile, the session and the app follow the Control Unit; [racing.md](racing.md#carrera-digital-control-unit) has how a run goes on it.

- **Track profile** ([profiles.md](profiles.md#connections)): always the main device, at most `CARRERA_CU_LANES` lanes without pins, up to `CARRERA_CU_TIMING_POINTS` timing points without inputs (the check lanes, sensor groups 2 and 3), its start key among the buttons (`KeyButton`), other devices with buttons and start lights only (`check_control_unit` in the store's `wiring.rs`).
- **Opening**: `hardware_opener` opens the cable through `Tap` (raw bytes in the controller log) and Bluetooth LE through `CuBluetooth`. `Opened::from(Cu)` (`carrera_cu.rs`) keeps the `CuController` (`Opened::cu`), and over Bluetooth LE the address reached (`Opened::address`, from the device id `carrera-cu-ble:<address>`). The `Link` holds the controller weakly as it holds an OSRP device's (`Link::control_unit`, `set_cu`).
- **Status**: `LinkStatus::control_unit` and `DeviceDto::control_unit` (schema `ControlUnit`) give its firmware, start lights (0 to 9), fuel mode switch (`FuelModeDto`) and pit lane adapter from the latest status (`CuController::state`), `null` before the first; race control shows it with the device's dot, the track test as a line of its own (`controlUnitText` in `ui/src/lib/controlUnit.ts`).
- **Start lights and the start key**: every start but practice's and every resume counts down on its lights; `TrackEvent::Key` is taken by the app (`App::start_key` in `app/events.rs`) as the track profile's entry says (`TrackProfile::key_action`, chaos without one). See [racing.md](racing.md#carrera-digital-control-unit).
- **Timer reset and mask** (`App::switch_control_unit` in `app/devices.rs`, called from `publish` before the drive is switched): a reset (`CuController::reset_timer`) when `Session::starts_begun` grew, so it goes out before the start key is pressed for that start; the mask (`set_mask`) of the cars not in `Session::lanes_in_run` and of cars 1 to 6 that are no lanes of the track, 0 in setup, between runs and after the end; sent when it changes and again after every attach (`mask_switched`). The connection itself sends it again after each light change.
- **Fuel and pit lane**: `FuelMode`, `Fuel` and `PitLane` go to the session (`session/control_unit.rs`), see [racing.md](racing.md#fuel-on-a-control-unit).
- **Search**: `GET`/`POST /api/diagnostics/carrera-cu-ble` (administrators, never during a run; `CuBluetooth::start_search`, `search`, schema `CarreraCuSearch`) list the Control Units nearby by `address` (else the system's id) and advertised name, for the track profile editor's address field (`ui/src/CarreraCuBleFields.svelte`).
- **Connector test**: see [Connector test](#connector-test).

Not yet: the position tower and lap counter display (`program`).

### The fake

`fake::FakeCu` (feature `fake`) plays the Control Unit over both framings (`serial()` and, through `FakeRadio` of fake Control Units nearby, Bluetooth LE with or without letters): the older or newer status and any version; passes queued before the status, each handed out twice if asked; the start lights' automaton with false starts, the start key at the track, ESC releasing from 1 if asked; the mask the lights clear; the timer reset (timer to 0, pit lane flags cleared, tanks filled unless the lights are on); fuel by the mode bits with the pit lane, refuelling and empty cars whose laps do not count; sector times; data words that take their time and hold back the start key; and faults: no answer, a wrong checksum, `#`, a late answer, standby (no answers at all), a cable pulled, a Bluetooth link cut or out of range. The crate's `tests.rs` runs the connection against it end to end.

### Not tried on a Control Unit

Only a real Control Unit can settle:

- whether the start key pressed by the service and at the track behaves as the service follows it (0 to 1 to the countdown, a countdown called off back to 1), and what the cars do after a false start and its new countdown;
- whether the pit lane flag of the adapter also comes with the fuel switch on OFF, and how long a car's flag stays after it drove off;
- whether a mask set during the countdown or right after lights out is taken before the first passes;
- whether its timer runs on through a race interruption and what a reset does to fuel;
- the start lights' timing, whether the cars are released at 7 or at 0 (lights out is reported at 7), what follows a false start, and whether a press during the countdown calls it off;
- whether it checks the host's checksums and answers in standby;
- AppConnect's own answers (with or without the letter), its MTU and whether it takes writes without response;
- whether DTR or RTS matter on the cable;
- how many passes it holds, and whether it reports laps of a car with an empty tank.

## Bepfe-Impulselektronik

`slotpilot-cc-bepfe` connects the Bepfe-Impulselektronik, a box with a light sensor and a power relay for each of up to 8 lanes, on an RS-232 port (also through a USB adapter). A track profile names it as `bepfe` ([its form in the editor](profiles.md#a-bepfe-impulselektronik-in-the-editor)). **It was never tried on a real box.** Its protocol is not described here (`CLAUDE.md`, "Confidential protocol material").

- `codec`: commands and messages, without I/O. Messages it does not know are kept unabridged.
- `clock`: the controller clock. A time that does not fit the clock as it ran counts from its arrival.
- `outputs`: what to send for relays and start light, only what changes.
- `host`: SlotPilot's side as a state machine that is given bytes and times, so its tests need no waiting.
- `connection`: the thread (`bepfe`), the controller and `open`/`open_port`/`start_at`, as in the other serial connectors.
- `fake` (feature `fake`): `FakeBox` with its state in `FakeState`.

**Wiring.** Inputs 1 to 8 are the light sensors, outputs 1 to 8 the relays. The levels of the wiring have no meaning and are ignored. A sensor may be start/finish, a timing point, an end of a speed trap or an end of a refuel zone. A refuel sensor, any button and start light lamps on relays are refused (`OpenError::Unsupported`), pins the box does not have too (`OpenError::Config`). For `Controller::io` an input is high for half a second after a pass.

**Relays.** They are off once the connection is open, until the service asks for power, and stay as they are when it ends. `Options::relays` is the setting of the track profile: `Standard` for relays that switch each by itself, `Classic` for relays that go off only all together, where the lanes that stay on lose power for a moment. `BepfeController::set_outputs` switches relays directly, for testing.

**Start light.** `Options::start_light` names the light at the box's own connectors: none, five reds, four reds and a green, or one red and one green. SlotPilot sets only its reds.

**Losing the box.** Opening gives up after 2 s without an answer (`OpenError::NoAnswer`); 3 s without a known message end the connection (`Ended::NoAnswer`), as does a failing port (`Timing`).

**Notices.** While the box's bridge switch is on, `Controller::power_bypassed` is true, for race control to warn. Changes of the bridge and of the chaos button (which is not evaluated), refused commands and unknown messages come as `Notice`s on `Bepfe::notices`; each different unknown message is logged once, 64 at most.

**What the service does with it.**

- **Track profile** ([profiles.md](profiles.md#a-bepfe-impulselektronik)): the store checks what the connector would refuse, so a wiring error when connecting means a box with fewer inputs or relays than wired. `connector.rs` turns the profile's `relays` and `start_light` into the crate's `Options` (`bepfe_options`); a test there holds the store's limits to the crate's. Both are part of the `Device`, so changing one connects anew.
- **Start light**: the service times it like lamps at outputs, through the session's `DeviceGroup`. The status lists it among the device's `start_lights` with its type and lamps (`own_start_light` in `devices.rs`): `f1` for five reds or four reds and a green, `traffic_light` for one red and one green. It stays dark in the start modes of other types. With four reds the fourth stays lit for the countdown's fifth step. It never blinks, having no yellow.
- **As another device** it has no clock samples: it is `syncing` for the first 5 s, then `unsynced`, and its passes count from their arrival.
- **Logs**: raw bytes go through `Tap`, `Notice`s through `ControllerLog::watch_notices`.
- **Tests**: `app/tests/bepfe.rs` runs races on the fake end to end: passes and power, chaos, the start light, a lost box, two devices on a port, the bridge.

Only a real box can settle which relay setting fits which box, how long the relays are off with `Classic`, what the relays do when the cable is pulled, when a green light comes on, and how lap times hold over a long evening. The handbook asks for reports ([If you have a box](../user/src/operations/hardware/bepfe.md#if-you-have-a-box)).

## Testing the wiring

Two pages for administrators in **Admin** → **Track & devices** test the hardware: the track test (**Test track profile**, `/track-test`) shows the chosen track profile's wiring live, and the connector test (**Test connector**, `/connector-test`, page title "Test a connector") connects a single controller by hand.

### Track test

`Controller::io` gives the levels of a controller's inputs and outputs (`None` for the simulator). `diag_api.rs` serves under `/api/diagnostics`:

- `App::diagnostics` (`Diagnostics.devices`: per device of the track profile its `DeviceDto`, clock, levels and controller info, each connected device having the last three);
- `App::set_lane_power` (relays switched by hand, only in setup and while the relay's device is connected, `can_switch`; a relay several lanes share switches all of them, `TrackProfile::relay_lanes`, so `power` says the same for each; the race takes the power back when it leaves setup).

`ui/src/TrackTestPage.svelte` polls it and shows a section per device:

- with its dot; the main device's open at first, each opened or closed by hand and kept so while polling;
- pins with their device's name when there are several;
- each lane's sensors, chaos buttons (every chaos entry of the profile's `buttons` with that lane, `laneChaosButtons`), refuel and timing points and relays read from their own device's levels; a relay other lanes share names them (`relaySharers` in `ui/src/lib/wiring.ts`), as switching it switches them too;
- each lane's ready buttons, if it has any, pressed or released (`laneReadyButtons`, `laneReadyStates`);
- the start buttons, each pressed or released (`startButtonStates`).

`ui/src/lib/wiring.ts` says what each pin means; a start light's outputs are listed in the order of its type's lamps, a drag tree's ambers among them, and named as the track profile editor names them (`lampUseText`: "red 3" of five-light start lights, just "red" of a light with one).

### Connector test

The connector test (`connector_test.rs`, also under `/api/diagnostics`, in setup only) connects:

- a Cockpit-XP controller, the Arduino Due on a port or the USB box (the only one, or by its number; settings typed in freely; `hardware_test_opener`);
- an OSRP device on a port, on the network or over Bluetooth LE;
- the Raspberry Pi's own GPIO pins;
- a Carrera Control Unit on its cable (raw bytes through `Tap`) or over Bluetooth LE (`Hardware::ControlUnit`): it has no pins, so the test logs what it reports instead (`controller_item`: `pass`, `sector`, `key`, `start_lights`, `lights_out`, `false_start`, `fuel_mode`, `fuel`, `pit_lane`; a leave comes with each pass and is left out) and refuses outputs (`unsupported`);
- a Bepfe-Impulselektronik on its port, with the relays and start light the connection names (the light is not lit by the test). It is taken to have all 8 inputs and relays. What it says besides is logged for a user to send in: `unknown_message` and `refused` with the bytes unabridged and escaped, each different one once and `MESSAGE_LIMIT` (200) per connection, then `messages_dropped`; `box_chaos` and `bridge` on each change;
- or a simulator of its own.

`POST` takes `connection` as a track profile's device names it, with an optional `device` (the profile's device id, only echoed in the test's status). It is read as the store's `ControllerChoice` and so checked the same way, the simulator's options played; `lanes` with the simulator only. The status gives the `connection` back as a track profile would hold it (`TestSpec::connection`), what is the default missing.

The test keeps a log: input changes with the controller's time, raw bytes through `Tap` if wanted, outputs set directly. It has no lanes, so no passes or chaos: those are tested on the track test page with a profile.

### Pin setup in the connector test

The pins of an OSRP device and of the Raspberry Pi itself are set up by the test's wiring (`WiringConfig::pin_setup`):

- At first `PinSetup::Every`: an input if it can be one, pulled up where it can be, else an output, low. Each of the Raspberry Pi's pins is a pulled-up input, but those in use or with a possible second job off.
- Then `PinSetup::Chosen` from the page's pin table (`PUT /api/diagnostics/connector/pins`, `ConnectorTest::set_pins`, checked against what each pin can do; the connection then opens again with them, logged as `pins_changed`).
- A race's connection sets up only the wiring's pins, `PinSetup::Wiring`.

The status's `pin_setup` lists each pin with what it can be and is (empty for the Cockpit-XP controllers, whose pins are fixed). The table's logic is `pinRows`, `pinChoices` in `ui/src/lib/connectorTest.ts`.

### Suspending the race's connections

A hardware test suspends only the service's connections that may be to the device tested (`Links::suspend_matching`):

- the same port by `same_port`;
- the same USB box number or either without one;
- an OSRP device's same uid or address, as named or found.

What follows:

- The state `testing` is set for those devices only; start is refused while the main device or a pausing one is tested.
- A simulator test suspends none.
- The connection the OSRP devices page has to a device found makes way too (`FoundDevices::take_for_test`, below).
- The connections resume once the port is closed again; stopping a test (`ConnectorTest::stop`) waits until that is done, so another may start at once.
- A test no page asks about for 30 s ends.

The test holds all this with a `Claim`, which gives everything back when it is dropped, also when a connector panics.

### Reading the pins

`POST /api/diagnostics/pins` with `connection` (as for the connector test) asks a device for its pins through its connector's `Describe`, with no wiring involved (`ConnectorTest::read_pins`). So the track profile editor gets them for a profile not saved, or one whose wiring the device refuses.

- It takes the device with the same `Claim` as a test and is refused for the same reasons: `not_in_setup`, `test_running`, `update_running`, `device_busy`, `unsupported`, `bad_request`. A test and a reading wait for each other for up to 5 s, then the later one is refused as `test_running`.
- While the service's own connection may still hold the device, it is tried again as in a test (`may_be_held`, up to 3 s).
- A device that cannot be opened or does not say is `device_not_read` (502), its `reason` a `ControllerError`.
- The answer (`DevicePins`: the known pins plus the firmware) is kept as after a connector test (`App::remember_tested`). The connector test's status and log stay as they were.
- The request blocks until the device has answered, on a thread for blocking work.

The button in the editor's devices table (`DevicesPanel.svelte`, logic in `ui/src/lib/readPins.svelte.ts`):

- `canReadPins`: it shows for the kinds in `reads_pins`, so a further connector that can describe its device needs no change in the UI.
- `readPinsButton`: disabled, with what is missing in its label, while the connection's fields name no device; busy while its device is asked, when the other rows wait too.
- `PinReader` belongs to `ProfilesPage.svelte`, so its answers outlast a change of tabs. Each is kept for its device as long as the connection in the form is the one asked (`follow`), and laid over the pins from `GET /api/diagnostics/pins` (`over`). That way they show where the `GET` cannot find them: a USB box without a number, or an OSRP device by its address, in a profile not saved. Newer pins of the same device from the service win.
- Neither an answer nor a failure changes the form.

### Host

`GET /api/diagnostics/host` (`ServiceHost`) says whether the service runs on a Raspberry Pi (`rpi_gpio`); only then, or where it is chosen already, the UI offers that kind (`offeredKinds`). It also lists the kinds whose pins can be read (`reads_pins`, from `readable_kinds`).

### OSRP devices on the network

`GET /api/diagnostics/osrp` lists the OSRP devices found on the network. The combo boxes of the uid and address fields in `ui/src/OsrpTcpFields.svelte` offer them (in the track profile editor and the connector test):

- fetched every 2 s and when a list opens;
- uid entries as `name · uid · board` with address and firmware below;
- address entries each host name and address with the device below, picking one also taking its port;
- logic in `ui/src/lib/osrp.ts` and `ui/src/lib/osrpChoice.ts`.

### Bluetooth LE search

`POST /api/diagnostics/ble` starts a search for OSRP devices over Bluetooth LE: a scan of a few seconds that connects to no device.

- Each device's uid comes from its scan response, else as the peripheral answered when this process last reached it, e.g. for a race.
- It answers `not_in_setup` while a run is under way.
- `GET` gives the last one (`BleSearch`: name, uid, board, firmware where known, `reached`: advertised, remembered, in use, unidentified).

`ui/src/OsrpBleFields.svelte` offers it in the combo box of its uid field (in the track profile editor and the connector test):

- entries with a uid as `name · uid · board`, how it is known and firmware below;
- the list's first entry starts a search and shows it running;
- failures such as `not_in_setup` show in the list and below the field;
- devices without a uid in a hint below it, `ui/src/BleUnidentified.svelte`, which the OSRP devices page shows below its list too.

### Serial ports

A serial port is entered with `ui/src/SerialPortInput.svelte` in the track profile editor and the connector test: typed in freely, or chosen from the ports the service finds.

`GET /api/diagnostics/ports` (`SerialPort`: name, `usb`, and `device`, what the USB descriptors say, `UsbDevice`) lists:

- USB ports first;
- on Linux each followed by its links in `/dev/serial/by-id` with the same USB details (`serial::by_id_links`/`with_links` in `slotpilot-cc-wiring`, `listed_ports` in the server's `diag_api.rs`).

Ports are listed, never opened.

The list is fetched afresh each time it opens, each port with its USB device below (`serialPortOptions`/`usbDetail` in `ui/src/lib/serialPorts.ts`, e.g. `Raspberry Pi · Pico 2 · serial E6614103E7`, else the vendor and product id).

Connectors open a port with `serial::open` of `slotpilot-cc-wiring` (8N1, no flow control):

- The Cockpit-XP Arduino Due raises DTR on opening (`raise_dtr`), as Linux does anyway, so the board behaves alike on every system.
- An OSRP device gets DTR and RTS lowered, since many boards restart when they change: the port opens with DTR as the system leaves it, then RTS goes low and only then DTR (`lower_lines`), as OSRP's section 3 asks, since an ESP32's own USB port restarts the chip while only RTS is high. Whether a driver on Windows or macOS raises a line on opening, and how a board takes it, is not tried on hardware yet.

### Combo box

`SerialPortInput.svelte` is built on `ui/src/ComboBox.svelte`, the one combo box of the UI: a field typed in freely with a chevron that opens a list floating over the page, so table frames do not clip it.

- Keys `ArrowDown`, `ArrowUp`, `Enter`, `Escape` (`KeyboardEvent.key`); logic in `ui/src/lib/combo.ts`, look in the global `.combo*` classes of `app.css`.
- An entry may carry a second line, `detail`, and the list may be headed by an `action` entry that runs something and stays open.
- `onpick` reports the entry picked; `.combo-labelled` puts a label above it.
- Entries may carry a `group` heading and be `disabled`, which the arrow keys pass over.
- Its text is monospace for codes such as pins, ports, uids, addresses and scales; `prose` gives names and free text the page's own font, as its known-values mode always has.

### Pick box

The combo box's known-values mode (`pick`, `chosen`, `onsettle`) is wrapped by `ui/src/PickBox.svelte`, which stands in for a `<select>` whose list may grow long (drivers, teams, cars).

- While open, the list keeps its order even if the entries change (live standings), and `Enter` never submits a form.
- Typing narrows the entries by any part of their text in any case (`pickOptions` in `ui/src/lib/pick.ts`); the first match is active so `Enter` picks it.
- The field shows the entry's text and keeps its value (an id).
- Text naming no entry is never taken: leaving the field takes only an entry named in full, else goes back to the current choice (`pickFromText`), `Escape` too.
- An entry with the value `''` is the empty choice (its text the placeholder, an emptied field picks it).
- With `create`, the list ends with an entry that makes something new of the text typed (`ComboOption.creates`), e.g. a guest. Typing never makes it active, so `Enter` alone does not pick it. While it is being made the field keeps the text and makes nothing twice.
- `resync` shows the current choice again when it changes, e.g. after a command was refused.
- `resets` makes it an action list ("add a driver …") that only reports the entry picked.

It is used for:

- the driver or team and car of a lane (`LaneAssign.svelte`);
- the drivers or teams added to the field (`FieldAdd.svelte`) and the cars of those without a row of their lane (`EntrantRow.svelte`);
- a team's new member (`TeamsPage.svelte`);
- and the driver at the controller in race control (`RaceStandings.svelte`).

### Controller connection fields

These fields come together in `ui/src/ControllerConnectionFields.svelte`: the kind of controller, then the fields of that kind; `kinds` limits the choice. It is used wherever a controller is chosen.

Logic is in `ui/src/lib/controllerConnection.ts`:

- `connectionValid`;
- `controllerFile` for a device's `connection` in the track profile, a Bepfe-Impulselektronik's relays and start light (`BEPFE_RELAYS`, `BEPFE_LIGHTS`) included, so that the connector test connects as the profile does; what only the editor sets (the simulator's options, an LED light's speed) is added by `connectionFile`;
- `deviceLink` for an OSRP device's link;
- `untriedKey` for the hint below the fields that a kind was not tried on a real device or track yet (now the Cockpit-XP Arduino Due, both Control Unit kinds and the Bepfe-Impulselektronik);
- `makerKey` for the notice below it that SlotPilot is independent of the maker of the devices (now both Cockpit-XP kinds, both Control Unit kinds and the Bepfe-Impulselektronik). `MAKERS` has an entry for every kind, so a new one has to decide; a new maker needs an entry there and its name in the UI texts (`profiles.maker.*`, in the form `profiles.independent` needs it).

### Connector test page

`ui/src/ConnectorTestPage.svelte` shows it, `ui/src/lib/connectorTest.ts` writes the log.

The track profile editor's Test button of a device row opens it in a new tab as `?device=&name=&connection=&lanes=` (`deviceTestUrl`, read by `deviceTestFrom`). The form starts with that connection and the test names the device while its fields still do (`namesDevice`).

For a Bepfe-Impulselektronik a hint above the pins says what they are and how to find the right choice for its relays by switching them one by one.

A page opened anew without a device in its address fills its fields from the status's `connection` (`testedFields`), so they show what the test under way, else the last one, was started with, for every kind; `lanes` and `raw` have fields of their own in the status. The page has no fields for the simulator's options (`halts`, `own_start_lights`), so it does not show those.

## OSRP devices page

Administrators list OSRP devices and, outside a run, change their settings, name them, restart them and update their firmware.

### List page

`/osrp-devices` (the page `osrp_devices`) is a list, `ui/src/OsrpDevicesPage.svelte` with `ui/src/lib/osrpDevices.ts`:

1. every OSRP device of the chosen track profile first, in its order and with the name it gives it (link `profile:<device id>`; the older `profile` opens the main device);
2. then the devices found (a serial port not opened yet marked as not known to be an OSRP device, `unopened`, with its USB device);
3. then those entered by hand (`ControllerConnectionFields` limited to the OSRP kinds, `deviceLink`) that this browser keeps (`osrp-devices` in `localStorage`, removable).

A device found or entered that is one of the profile's is not listed twice. The list connects to no device. A hint below it (`osrp_devices.radios_hint`) says why a device with the OSC firmware may be missing: OSRP lets a device switch its other transports off while a connection is active, and that firmware does so until 30 s after its end. The list page (`sortFoundDevices`; `withDevice` in `api/controllers.ts`) shows them in its `DataTable`.

### Device page and access

Each device opens at `/osrp-devices/<id>/manage` (editor action `manage`, the id being the device's link) in `ui/src/OsrpDeviceDetail.svelte` with the tabs **Overview**, **Settings** and **Firmware**, each tab only for what the device reports; logic in `ui/src/lib/controllerPage.ts`.

The page is in **Admin** → **Track & devices**, for administrators only (`manage_controller` in `permissions.ts`, `pageNeeds` in `menu.ts`). Race control neither sees nor changes anything there, and the whole `/api/controller` API answers it `forbidden`. An OSRP device of the chosen track profile is managed while it is connected, through its own link.

### API

`controller_api.rs` (tag `controller`, experimental) serves:

- `GET /api/controller`: the kind of controller, the `state` of its connection (`DeviceState`), `may_change` = `App::waits_in_setup`, `old_firmware` while the device runs a firmware of an older OSRP, and the device:
  - what `HELLO` said (uid, name, board, firmware, proto, boot, `trial`, `cfg`; `foreign_cfg` when the configuration in force is not SlotPilot's, `found_cfg` for one found and replaced),
  - transport, port or address, capabilities, `update_max`,
  - its settings read afresh with `SETTINGS`, as `ControllerSetting` (none with `brief`, which the devices list uses, so it asks the track profile's devices nothing),
  - but while a run is under way or the start lights count down nothing is asked of the device and the settings read last are shown, `known_settings`.
- `PUT /api/controller/settings`, `POST /api/controller/restart`, `PUT /api/controller/name` (below).
- The firmware routes (below).

### Settings

`PUT /api/controller/settings` (`{changes: {key: value}}`, in setup only):

1. `OsrpController::change_settings` checks each value.
2. Then it sends one `SET` per setting over any transport. Each is guarded by "in setup" right before it goes out (`Guard`, `request_guarded`; a run begun meanwhile gives `not_in_setup`).
3. After a refused line it sets those it changed before back to the values read (not secrets, whose values are never read).

Errors: `unknown_setting`, `invalid_setting_value`, `device_refused`, `not_in_setup`, `not_connected`, `unsupported`.

### Restart

`POST /api/controller/restart` (in setup only). A device refuses `RESTART` while a configuration is in force, so a track profile's device is:

1. first let go by the race's connection (`apart`: `Link::suspend`, which says `BYE`),
2. restarted on a connection of its own, which ends with the answer (`OsrpController::restart_and_close`: no `BYE` and no new connection after the restart),
3. and handed back.

A device found with another program's configuration gives `foreign_configuration`.

### Name

`PUT /api/controller/name` (`{name}`, outer spaces dropped, in setup only): `OsrpController::set_name` sends `NAME`.

- Every device takes `NAME`, whatever its capabilities, so the page (`ui/src/OsrpDeviceName.svelte`) offers **Rename** for each, also with another program's configuration in force, which a name does not touch.
- `unsupported` when the device answers that it cannot store one (`nameFailureText` says so);
- `invalid_device_name` for more than 32 bytes or a quote, backslash or control character, checked before sending and in the page by `deviceNameProblem`, or when the device answers `too_long` or `bad_args`.

### Firmware check

Firmware routes work in setup and while no update runs (`update_running`).

`POST /api/controller/firmware/check` says what an image is (`firmware.rs`):

- size against `CAP update max=`;
- an ESP-IDF image's chip, version and project;
- the OSC firmware's image mark (ESP32, Pico 2 and Arduino Due):
  - 48 bytes anywhere in the image, once: the magic `\x7fOSC image mark\x03`, then the board as `HELLO` names it and the firmware version, 16 bytes each, zero-padded, so the version shown comes from the image;
  - the marks `\x01` and `\x02` of older OSRP images make `old_osrp`, refused with `old_osrp_image`;
  - an ESP-IDF image's version comes from its application description first.

The image is held against the board (`fits_board`): the mark exactly, else the ESP32 variant exactly.

An Arduino Due image (`arduino-due`) whose reset vector, the little-endian word at offset 4, is not below 0x80000 is linked for the cable, not the update: `update_image` false, refused with `not_update_image`.

### Firmware update

`POST /api/controller/firmware` (`?version=`):

- takes the raw body up to 16 MiB, read only after the login is checked;
- one upload at a time (`uploads`) and within five minutes (`bad_request` for one broken off or stalled);
- works over a serial link only (`serial_only` otherwise).

Further refusals:

- `wrong_board`;
- `firmware_on_trial` while the device still runs the last update's firmware on trial (`trial` in `HELLO`);
- `foreign_configuration` for a device found with another program's configuration.

It runs the update as a job in memory (`FirmwareUpdates`, `UpdateJob` with an `open` for a connection of its own, a `finish` and a `Guard`): once it counts as running, `open` first lets a track profile's device go from the race's connection, and `finish` hands it back.

1. `OsrpController::update` sends the image (state `running`; with everything `sent`, the device checks it); a broken connection begins again from `UPDATE BEGIN`, up to three times. `sending_left_s` says about how long sending still takes, by the pace of this attempt, from three seconds on.
2. After `APPLY`, also one whose answer is lost, it waits for the device to greet with another `boot` (state `restarting`).
3. Then (state `confirming`, `keep_in_s`) it waits for its `KEPT`, which a device sends for the first valid line at least 60 s after `HELLO`. A restart meanwhile or the firmware before is `rolled_back`; no `KEPT` within `TRIAL_LIMIT` is `not_kept`.
4. Then the image's own version (else the one `?version=` gives, which only ever warns) is done, else done with a `warning`.

While it runs `App::firmware_updating` refuses start and resume with `update_running`. It is followed with `GET /api/controller/firmware` (`FirmwareUpdate`), which gives the last update of whichever device; `this_device` says whether it is that of the device the request names (`?device=`), which has no connection of its own to be known by meanwhile (`is_updated`: by its uid while it is connected, else by the link that began the update, a serial port under any of its names). In the list of devices it is marked `updating`. The update is not kept over a restart of the service.

The blocks go one at a time, as OSRP asks, but each as soon as the one before is answered: they are handed to the connection's thread together (`Follow` in `device.rs`), which sends the next one itself. Handed over singly, each would wait out reads of the port without news (20 ms each). What the race's side of the connection needs and the `PING` every second still go in between.

### Devices found

Devices found are in `osrp_devices.rs` (`GET /api/controller/devices`, `FoundDevice`). SlotPilot never opens a connection just to list or choose devices (serial, TCP or BLE). The list holds only what devices give away without one (`find_devices`; `Reach::ports`/`announced`/`nearby` never connect, only `info` and `manage` do, when a page opens a device):

- The USB serial ports with their USB descriptors (`usb`: vendor and product id, manufacturer, product, serial number).
  - They name the chip the port is on, never which OSRP device answers there, so `uid` stays `null` until the port is opened.
  - They come from `slotpilot_cc_wiring::serial::ports`, as for the ports offered in `GET /api/diagnostics/ports` (USB first): by the port type the serial crate gives, `UsbPort`, else for an unknown type by the names `ttyUSB*`, `ttyACM*`, macOS's `cu.usb*`; never built-in, PCI or Bluetooth ports.
  - They are listed in any state of the service, since listing touches no port.
- The devices announced on the network (their mDNS TXT record: uid, name, board, firmware, proto).
- Those in the last Bluetooth LE search (`POST /api/diagnostics/ble`, on demand) that have a uid.

The track profile's devices and the one this page manages (`managed`) are described from their connections:

- The track profile's devices are `profile:<device id>` (`?device=` left out the main device).
- Each is described through its own link with `profile_device`, its id, and `profile_name`, also on `GET /api/controller` (`profile_device` finds the track profile's device a link names).

### Opening a device

Opening a device (`GET /api/controller?device=`, `found_to_change`) connects to it with `osrp::manage` (never to one of the race's devices named so). A serial port where no OSRP device answers gives `no_osrp_device`, one with a firmware of an older OSRP `old_firmware`.

Each device has a `link` (`serial:<port>`, `tcp:<uid>`, `ble:<uid>`, `DeviceTarget`) that every other request of the page takes as `?device=`. It also takes a device named by hand that is not in the list, on a serial port or at a network address (`tcp:<host>:<port>`, an IPv6 address in brackets; `profile_device` holds it against the track profile's addresses).

`Chosen`, `choose`: a link naming one of the track profile's devices means that device, managed through its link. It names one:

- by port (`same_port`: COM ports in any case and with `\\.\` or without, never opened to tell; macOS's `/dev/tty.X` as `/dev/cu.X`; links such as `/dev/serial/by-id/…` resolved);
- by uid as the profile names it or as the connected device says (`has_uid`).

A device found that turns out by its `HELLO` answer to be one of the track profile's is let go at once, without `BYE`, and refused with `profile_device`. Its newest `HELLO` took it over from the race's connection, which greets it again and goes on without a break.

### Managing a found device

A device found is managed through one connection at a time (`FoundDevices`, over the `Reach` trait: `HardwareReach`, `FakeReach` in tests). `osrp::manage` sends no configuration, no `START`, no `OUT`, so a spare keeps what its own track needs. It closes with `BYE` only when no configuration is in force, so another program's configuration stays (`controller_page.foreign_cfg`).

The connection is opened only in setup and while no update runs. A thread closes it:

- when a run begins;
- after a minute unused;
- once the track profile uses the device (`Wanted`), as after choosing a profile with its port, so the race's connection gets it within its next try;
- or when its connection ended.

It is closed before an update of it, which opens a connection of its own.

`FoundDevices` connects and says goodbye outside the lock of the session (one opening at a time apart), so listing the devices never waits for a connection. A connector test of a controller takes the device first (`take_for_test`, called by `ConnectorTest::start`):

- The session ends if it may be with the device tested (`Tested::may_be`): the same port by any name (`same_port`), or an OSRP device not known to be another one, as a device takes whichever host greeted it last, over any transport.
- Until the test is over such a device is not opened again: a page still open gets `device_in_test`, asks on and shows the device again after the test. Once the test connected, its uid tells the others apart.
- Work under way is never cut off (`Managed` marks it while a request holds one): the test waits up to 3 s for it, then is refused with `device_busy`, and with `update_running` while a firmware update runs.

Settings, name, restart and firmware work as for the track profile's devices.

### Firmware tab

The firmware tab (`ui/src/ControllerFirmware.svelte`, `showsFirmware`, `updatesHere`, `takesUpdate`, `versionFromFileName`):

- shows only for a device that can be updated and says to connect it over USB while it is reached otherwise;
- offers the update only where the service takes it (`takesUpdate`): not while the last update's firmware is on trial or another program's configuration is in force, each said in a hint, nor for an image the check finds wrong;
- shows the check of the image chosen last only (`Latest`), as the answer for one chosen before may come after it;
- stays mounted while another tab is shown, with the image chosen.

The page itself (`OsrpDeviceDetail.svelte`) hands the image over and follows the update, since it has no device meanwhile; what it shows is worked out in `ui/src/lib/firmwareUpdate.ts` (`pageShows`):

- from the click to the result, `FirmwareUpdateStatus.svelte` above the tabs: a step with a progress bar (uploading, sending with percent, bytes and the time left, checking, restarting, the trial with its countdown), then done or why it failed. Only the step and the result are announced to screen readers;
- the same when it is opened or loaded again in the middle, in any browser, by `this_device`;
- no tabs and no "not connected" while the update has the device; afterwards that SlotPilot connects again, then the device with the firmware tab and the result. A device still missing after that is said to be not connected as ever;
- the result of an update from before the page was opened only in the firmware tab;
- it asks first when the page is left meanwhile (back, the side menu, the browser's buttons, or closing the tab), through the editor frame's `guard`.

Settings changed or a name typed and not saved ask as in any editor.

### Overview and settings tabs

The page shows:

- the facts (global `dl.facts`);
- the settings grouped as the device asks (`groupSettings`) with one input per type, secrets write-only (a stored one can be cleared), unknown types read-only with a note (`lockedBecause`);
- the restart button (not while another program's configuration is in force);
- parts only for the capabilities reported.

The device's own texts (English) are shown as they are, except for the settings the OSC firmware offers, whose label, help, group and choices `ui/src/lib/oscSettings.ts` shows in the UI's language:

- `radios` with its choices `wifi` and `ble`;
- `wifi_ssid`, `wifi_password`;
- `eth_address`, `eth_netmask`, `eth_gateway`;
- the groups `Radio` and `Ethernet` (`radio_settings` and `ethernet_settings` in its core).

Unknown keys keep the device's words.
