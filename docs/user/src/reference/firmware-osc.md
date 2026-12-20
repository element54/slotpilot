# Firmware OSC

OSC (Open Slot Central) is an open firmware for off-the-shelf boards that turns them into a track controller speaking OSRP. It reports the track's sensors, switches the track power and other outputs, and cuts the power by itself when a chaos button is pressed. Without a host it runs the track on its own with the configuration a host set last.

In SlotPilot:

- **Connecting**: over USB, the network or Bluetooth LE, see [OSRP devices](../operations/hardware/osrp.md).
- **Wiring**: its sensors, chaos inputs and outputs are wired in the track profile, see [Wiring](../race-control/track-profiles.md#wiring) and [Buttons](../race-control/track-profiles.md#buttons).
- **Name, settings and firmware update**: on [the OSRP devices page](../operations/hardware/osrp-devices-page.md).

Which boards it runs on, how to flash it and its pins are in the [OSC handbook](https://element54.github.io/firmware-osc/dev/); its source is at [github.com/element54/firmware-osc](https://github.com/element54/firmware-osc).

<!-- After the first firmware release, point the OSC handbook link to latest/ instead of dev/. -->
