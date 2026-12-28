# Cockpit-XP controllers

SlotPilot works with two Cockpit-XP controllers, the Cockpit-XP Arduino Due and the Cockpit-XP USB-Box, as they are, with their original firmware: you do not flash or change anything on them. This page shows which variants it knows, how you set them up in a track profile, and what to keep in mind.

> **Note:** Up to version 0.2.0 these devices were called "Legacy Arduino Due" and "Legacy USB-Box". Track profiles from then keep working, also when you import them.

## Variants

| Kind | Connection | Inputs / outputs |
|---|---|---|
| **Cockpit-XP Arduino Due** | USB serial port | 32 inputs and 15 outputs, or 47 inputs without outputs |
| **Cockpit-XP USB-Box** | USB | 8 inputs and 8 outputs, 12 inputs and 4 relays, 16 inputs, or 16 outputs |

The controller reports its variant when SlotPilot connects. Its inputs and its outputs are each numbered from 1.

Click **Read pins** in the controller's row on the track profile's **Devices** tab, and the track profile editor knows the variant: the device's settings say how many inputs and outputs it has, and the pin fields offer those numbers. It also works while the profile's wiring does not fit the controller. The same happens once the controller has been connected, with the track profile or on **Test connector**. See [Reading a device's pins](../../race-control/track-profiles.md#reading-a-devices-pins).

> **Note:** The Cockpit-XP Arduino Due restarts when it is asked, which takes a few seconds, and what its outputs do meanwhile is up to the board. Read its pins only while nobody is racing. The Cockpit-XP USB-Box answers at once.

### Pins of the Cockpit-XP Arduino Due

SlotPilot shows a pin of the Cockpit-XP Arduino Due with its Cockpit-XP number and the name of the pin on the Arduino board, e.g. `3 · D8` for input 3. In a pin field you can type either; a plain number is always the Cockpit-XP number. An input and an output with the same number are different pins. The [Cockpit-XP wiki](https://wiki.cockpit-xp.de/xpdashboard/doku/03_Hardware/Arduino-Due/) lists all of them.

- Until its pins have been read or the controller has been connected once, only inputs 1 to 25 show their board pin, as the others depend on the variant.
- The variant with 47 inputs has no outputs and no input 27: its inputs are 1 to 26 and 28 to 48.

The pins of the Cockpit-XP USB-Box have numbers only.

## Setting one up in a track profile

1. Add a device of the kind **Cockpit-XP Arduino Due** or **Cockpit-XP USB-Box** on the track profile's **Devices** tab, as [Hardware](../hardware.md#choosing-a-device-in-a-track-profile) describes.
2. Fill in its connection:
   - **Cockpit-XP Arduino Due**: the **Port**, e.g. `/dev/ttyACM0` or `COM3`. On Linux, prefer the name under `/dev/serial/by-id` (see [Serial ports](../hardware.md#serial-ports)).
   - **Cockpit-XP USB-Box**: the **Box number**. Leave it empty (**automatic**) to take the only box plugged in, whatever its number. Only several boxes need it. Box numbers go from 1 to 255.
3. Wire the lanes to its inputs and outputs and click **Save**.

## Access rights

- **Linux**: the Cockpit-XP Arduino Due needs the `dialout` group (`uucp` on Arch Linux), the Cockpit-XP USB-Box a udev rule. Both are described in [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux).
- **Windows**: the Cockpit-XP USB-Box must use the WinUSB driver, as the box's original setup installs it.
- **macOS**: no setup.

## What works

The Cockpit-XP controllers do everything their inputs and outputs are wired for:

- start/finish sensors, refuel sensors and refuel zones, timing points and speed traps;
- track power relays per lane;
- chaos buttons and chaos switches, with or without a lane;
- start buttons (see [Start buttons](../../race-control/track-profiles.md#start-buttons));
- ready buttons of the lanes (see [Ready buttons](../../race-control/track-profiles.md#ready-buttons));
- start light lamps at their outputs.

A chaos button or switch counts once it has held its level for 30 ms, so a bouncing contact calls chaos only once.

Lap times come from the controller's own clock.

Test the wiring with **Test track profile** and **Test connector** (see [Testing the wiring](../hardware.md#testing-the-wiring)). On **Test connector** a Cockpit-XP controller's pins are fixed.

## Known limits

- **A Cockpit-XP USB-Box that is not the main device** is matched to the main device's clock only to about ±30 ms. The track profile editor warns when you put timing inputs on such a box. As the main device it keeps the race clock itself, so this does not apply.
- **Input 12 of the relay card with 12 inputs and 4 relays**: that box switches all its relays off by itself while input 12 is low. Use input 12 there only for a chaos button that is active when low. The editor warns when input 12 of a Cockpit-XP USB-Box is used for anything else.
- **No input or output above 16** on a Cockpit-XP USB-Box.
- **Relays stay as they were** when the connection is lost: a Cockpit-XP controller does not switch its outputs off on its own. Keep a way to cut the track power by hand.
- **Lamps on a Cockpit-XP USB-Box** change a moment after the lights on screen.
- **Several boxes**: without a box number in the track profile, SlotPilot refuses to guess and says that several boxes are plugged in (see [When it does not connect](#when-it-does-not-connect)).

## When it does not connect

Race control shows a notice for each device that is not connected, with one of the messages below, and tries again every few seconds (see [In race control](several-devices.md#in-race-control)).

| Message | What to do |
|---|---|
| the serial port cannot be opened. | Check the port name, that the controller is plugged in, and that no other program has the port open. |
| the service may not open the device. … | On Linux, add the service's user to the `dialout` group (`uucp` on Arch Linux) for the Cockpit-XP Arduino Due, or install the udev rule for the Cockpit-XP USB-Box; see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux). |
| no Cockpit-XP USB-Box with this box number is plugged in. | Check that the box is plugged in and the box number is right, or leave the number empty for a single box. |
| several Cockpit-XP USB-Boxes are plugged in; enter the box number in the track profile. | Enter the box number. |
| the controller does not answer. | Check the cable, and that the controller has power and runs its original firmware. |
| the controller reports an unknown board. | The controller is not one of the variants SlotPilot knows. |
| the wiring in the track profile does not fit the controller. | The track profile uses a pin the controller does not have. Click **Read pins** in its row on the **Devices** tab, then check the pin numbers against its inputs and outputs. |

## Independence from Cockpit-XP

SlotPilot is an independent project, not affiliated with or endorsed by the makers of Cockpit-XP. Cockpit-XP is a name of its owner.
