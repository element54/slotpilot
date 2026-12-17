# Raspberry Pi

This page helps you choose how to run SlotPilot on a Raspberry Pi, and what to know about its pins and Bluetooth.

It needs Raspberry Pi OS in 64-bit, bookworm or later. You install the Debian packages for `arm64`: `slotpilot_…_arm64.deb` and `slotpilot-desktop_…_arm64.deb`.

## With or without a desktop

There are two ways, both described on the Linux page:

| Way | When to use it | What you do |
|---|---|---|
| **[With a desktop](linux.md#debian-ubuntu-and-raspberry-pi-os-with-a-desktop)** | The Raspberry Pi has a screen and you work at it. | Install both packages and start **SlotPilot** from the menu. |
| **[As a system service, without a desktop](linux.md#as-a-system-service-without-a-desktop)** | The Raspberry Pi is at the track and runs SlotPilot all by itself. | Install only `slotpilot` and switch the system service on. It starts whenever the Raspberry Pi starts. Open SlotPilot in a browser on another device at `http://<the Raspberry Pi's address>:8080`. |

> **Note:** Do not use both at once: only one of them can listen on the port.

## The Raspberry Pi's pins

The Raspberry Pi's own pins can be a device of the track, for sensors, track power and start lights: see [Raspberry Pi GPIO](../hardware/raspberry-pi-gpio.md).

The system service may use them right away. On the desktop, your own user needs to be in the group `gpio`.

## Bluetooth

For devices over Bluetooth LE, BlueZ must be installed. Pairing is described on [OSRP devices](../hardware/osrp.md#osrp-devices-over-bluetooth-le).

If you install BlueZ after the package `slotpilot`, the system service needs to be added to its group: see [Rights](linux.md#rights).
