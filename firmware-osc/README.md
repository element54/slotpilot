# OSC: Open Slot Central

Open firmware for a slot-car track controller that speaks
[OSRP, the Open Slot Racing Protocol](../osrp/). It reports the sensors of
an analog track with microsecond timestamps, switches the track power and
other outputs, and cuts the power by itself when a chaos button is pressed
(OSRP links). SlotPilot talks to it as the controller kind `osrp_serial`
or `osrp_tcp`.

Licensed like the rest of the repository under GPL-3.0-or-later.

## Status

| Part | State |
| --- | --- |
| OSRP core (`esp32/components/osrp`): lines, session, configuration, debouncing, events with acknowledgement and resending, outputs, safe state, links, stored configuration | done, tested on the host |
| Simulator on the host (`osc_sim`, OSRP over TCP) | done |
| ESP-IDF firmware for the ESP32-C3: GPIO edges with timestamps, USB Serial/JTAG, Wi-Fi with a setup access point, TCP on port 7350, mDNS, storage in NVS | next |
| Firmware update, Bluetooth LE | later |

The first board is an ESP32-C3. The core has no hardware code, so other
ESP32 chips (and other microcontrollers) only need the glue.

## Layout

- `esp32/components/osrp/`: the OSRP core in C++17 without hardware; an
  ESP-IDF component on the device, a plain library on the host. The
  firmware hands it the host's lines, the input edges and the time
  (`osrp::Device`) and reaches the pins and the flash through
  `osrp::Hardware` and `osrp::Storage`.
- `esp32/host/`: the tests of the core, against the language-neutral
  [test vectors](../osrp/test-vectors/) that SlotPilot's connector uses
  too, and the simulator.

## Tests and simulator on the host

Needs CMake and a C++17 compiler:

```sh
cmake -S firmware-osc/esp32/host -B build/osc-host
cmake --build build/osc-host
ctest --test-dir build/osc-host --output-on-failure
```

`build/osc-host/osc_sim [port]` runs the core on TCP port 7350 (or the one
given) with simulated pins (those an ESP32-C3 offers a track). Type
`p <pin>` for a car passing (the pin low for 3 ms), `l <pin>` and
`h <pin>` to set a pin low or high, `q` to quit; outputs the host switches
are printed. Point a SlotPilot track profile at it:

```json
"controller": {"kind": "osrp_tcp", "host": "127.0.0.1"}
```

SlotPilot's connector is tested against it in CI:
`OSRP_SIM=127.0.0.1:7350 cargo test -p slotpilot-cc-osrp -- --ignored`
with the simulator running and cars passing pin 4.

## ESP32-C3 pins

OSRP numbers pins 1 to 64 by their GPIO number. Not offered to a track:
GPIO 0 (OSRP has no pin 0), GPIO 12–17 (flash on most modules), GPIO 18
and 19 (USB). GPIO 2, 8 and 9 are strapping pins: usable, but nothing
wired to them may pull them the wrong way at power-up.
