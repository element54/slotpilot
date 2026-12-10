# OSC: Open Slot Central

Open firmware for a slot-car track controller that speaks
[OSRP, the Open Slot Racing Protocol](https://github.com/element54/osrp). It reports the sensors of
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
| ESP-IDF firmware for the ESP32-C3 (`esp32/main`): GPIO edges stamped in the interrupt, USB Serial/JTAG, Wi-Fi with a setup access point, TCP on port 7350, mDNS, storage in NVS | builds; not yet tried on a board |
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
  [test vectors](https://github.com/element54/osrp/tree/main/test-vectors) that SlotPilot's connector uses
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

## Building and flashing (ESP32-C3)

Needs [ESP-IDF](https://docs.espressif.com/projects/esp-idf/) 6.1 or
newer. The mDNS component is fetched from the ESP Component Registry on the
first build (`dependencies.lock` pins its version).

```sh
. $IDF_PATH/export.sh
cd firmware-osc/esp32
idf.py set-target esp32c3     # once
idf.py build
idf.py -p /dev/ttyACM0 flash  # the C3's own USB port
```

CI builds it in Espressif's `espressif/idf` image and keeps the binaries as
an artifact.

USB Serial/JTAG speaks only OSRP: the firmware has no console. Its log
messages (warnings and errors, and a few of its own) reach the host as OSRP
log lines; the ROM's boot messages are not OSRP lines and hosts drop them.

## Wi-Fi setup

Without a network stored, or when it cannot join for 20 s, the controller
opens an open access point of its own, `OSC-<last four digits of the uid>`.
Join it and open http://192.168.4.1/ to enter the network's name and
password; the controller restarts and joins it, and the access point is
gone. Holding the BOOT button for 5 seconds forgets the network.

Once joined, it is `osrp-<uid>.local`, listens on TCP port 7350 and
announces itself by mDNS (`_osrp._tcp`), so SlotPilot finds it by its uid.
A host on USB and one on TCP do not share the device: a new TCP connection
takes over, and so does a host on USB that says `HELLO`.

## ESP32-C3 pins

OSRP numbers pins by their GPIO number. Offered to a track: GPIO 1, 3, 4, 5,
6, 7, 10, 20 and 21, each as input (with pull-up or pull-down) or output.
Not offered: GPIO 0 (OSRP has no pin 0), 2 and 8 (strapping pins; many
boards have an LED on 8), 9 (the BOOT button, see above), 11 (flash supply),
12–17 (flash), 18 and 19 (USB). GPIO 20 and 21 are the UART pins, free
because the firmware has no console.
