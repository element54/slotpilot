# OSRP devices

This page shows how you connect an OSRP device over USB, the network or Bluetooth LE, and what SlotPilot does with it. How you set a device up on the **OSRP devices** page and update its firmware from SlotPilot is on [The OSRP devices page](osrp-devices-page.md).

OSRP (Open Slot Racing Protocol) is an open protocol between race software and the controller at the track.

- **The protocol** is specified at [github.com/element54/osrp](https://github.com/element54/osrp). SlotPilot speaks the specification as of its commit `94d7838`.
- **OSC** (Open Slot Central) is an open firmware for it: [github.com/element54/firmware-osc](https://github.com/element54/firmware-osc). The boards it runs on, how to flash it and its pins are in its handbook: see [Firmware OSC](../../reference/firmware-osc.md).

## Connections

Choose one of three kinds for the device on the track profile's **Devices** tab (see [Choosing a device in a track profile](../hardware.md#choosing-a-device-in-a-track-profile)):

| Kind | Fields | Notes |
|---|---|---|
| **OSRP (serial)** | **Port** | Over the USB cable. The only way to update the firmware. |
| **OSRP (network)** | **Find the device**: **By its uid (recommended)** with its **uid**, or **At a fixed address** with **Address** and **TCP port** (default 7350) | Over Wi-Fi or a network cable. |
| **OSRP (Bluetooth LE)** | **uid** | Paired once in the operating system. |

The uid is the device's fixed id. A track profile always knows the device by it, so renaming the device or giving it another address changes nothing in the track profile.

An OSRP device names its pins itself, e.g. `DI1`. Click **Read pins** in its row on the track profile's **Devices** tab (see [Reading a device's pins](../../race-control/track-profiles.md#reading-a-devices-pins)), and the pin fields of the track profile editor list its pins with their names. The same happens once the device has been connected (with a track profile, on **Test connector** or, for a device found there, by opening it on the [OSRP devices page](osrp-devices-page.md)), in a new track profile too. You can then type a pin's number or its name. Until then, type the numbers; a name typed gets a note that says so.

Over USB a track profile knows the device only by its port, so the editor shows the pins of the device last seen on that port. If a different board is plugged in there now, it offers no pins until you read them or that board has been connected once. The device's settings on the **Devices** tab name the device the pins come from.

## Over USB

1. Plug the device into the machine that runs SlotPilot.
2. Choose **OSRP (serial)** and pick its **Port** from the list. On Linux the name under `/dev/serial/by-id` stays the same when you plug boards in again (see [Serial ports](../hardware.md#serial-ports)).
3. On Linux the service needs the `dialout` group (`uucp` on Arch Linux; see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux)).

## Over the network

The device has to be on your network first:

- **With the OSC firmware**: plug it in over USB, open it on the [OSRP devices page](osrp-devices-page.md) and enter your Wi-Fi in its **Settings** tab (see [Settings on the device](osrp-devices-page.md#settings-on-the-device)).
- **A board with a network cable** needs nothing for a router that hands out addresses.

Then:

1. Choose **OSRP (network)**.
2. Under **Find the device**, keep **By its uid (recommended)**.
3. Open the list of the **uid** field. It shows the devices found on the network as name · uid · board, with their address and firmware below. Pick yours.
4. Click **Save**.

If the device is not in the list, it may still be connected over USB: the OSC firmware switches Wi-Fi off meanwhile, see [A device does not show up on the network](osrp-devices-page.md#a-device-does-not-show-up-on-the-network).

SlotPilot finds the device by its uid wherever it is on the network, also when its address changes.

> **Note:** Choose **At a fixed address** only if the device cannot be found by its uid, e.g. in another network. The **Address** list offers the devices found as well, e.g. `osrp-7c1f0a93d2e4.local` or `192.168.1.20`.

## OSRP devices over Bluetooth LE

SlotPilot never pairs a device itself: pair it once in the operating system, then choose it in the track profile.

### Pairing

Before pairing, open the device's pairing window as its firmware documents (e.g. a short press of a button); a device with no bond yet takes one anyway. The device advertises as `OSRP <name>`, or `OSRP <uid>` without a name.

- **Raspberry Pi and Linux without a desktop**, with `bluetoothctl` (package `bluez`):

  ```
  bluetoothctl
  power on
  agent NoInputNoOutput
  default-agent
  scan le
  # wait for "OSRP …" and note its address, e.g. 7C:1F:0A:93:D2:E4
  scan off
  pair 7C:1F:0A:93:D2:E4
  trust 7C:1F:0A:93:D2:E4
  quit
  ```

  `bluetoothctl info <address>` shows `Paired: yes` and `Bonded: yes` once it worked.

  The service talks to BlueZ over D-Bus. A service running as a user without a desktop session needs to be in the `bluetooth` group (Debian, Raspberry Pi OS; see [Rights](../installation/linux.md#rights)).
- **Linux with a desktop**: the Bluetooth settings, "add device", then the `OSRP …` entry.
- **Windows**: Settings → Bluetooth & devices → Add device → Bluetooth, then the `OSRP …` entry.
- **macOS**: the first connection asks for Bluetooth permission for the program (or the terminal it runs in); allow it under System Settings → Privacy & Security → Bluetooth. Bluetooth LE devices like this one often do not show in the Bluetooth settings. macOS then asks to pair when SlotPilot first connects, which needs the pairing window open at the device.

> **Note:** When the device's bond was cleared at the device (e.g. by holding a button, as its firmware documents), remove the device in the operating system too and pair it again: `bluetoothctl remove <address>`, "Remove device" on Windows, "Forget this device" on macOS.

### Choosing the device

1. Choose **OSRP (Bluetooth LE)** for a device on the track profile's **Devices** tab.
2. Open the list of the **uid** field and pick **Search for devices nearby**. The search takes a few seconds.
3. Pick your device from **Devices nearby (Bluetooth LE)**, or type its uid.
4. Click **Save**.

About the search:

- It runs only when you ask for it, never during a run.
- It connects to no device: it reads each device's uid from what the device advertises. A device that SlotPilot reached before is also known by what it answered then.
- A device that advertises no uid is listed below the field but cannot be chosen.

The service then finds the device by its uid alone, never by its name or address. After a short break it reconnects and the race goes on; otherwise it tries again every few seconds.

## What SlotPilot does with the device

| When | What SlotPilot does |
|---|---|
| **Connecting** | It greets the device, checks that it is the one the track profile names, and sets it up with the track profile's wiring: its pins, the outputs' off levels from the track profile, and its chaos inputs, which switch the outputs off in the device itself. Before the race begins, it switches every output off. |
| **Reconnecting** | The device keeps its outputs and its setup when the connection breaks. So after a short break (a Wi-Fi drop, a moment out of Bluetooth range), after a crash of the service, or when another connection of SlotPilot's own took over, SlotPilot reconnects and the race goes on; passes made meanwhile are added with their times. While it reconnects, race control sees "Connection interrupted, reconnecting …". If the device is not back about 13 s after it was last heard, the connection is lost (see [When a device fails during a run](several-devices.md#when-a-device-fails-during-a-run)). It sets the device up anew only when its setup differs. |
| **Another setup found** | If the device held the setup of another program, or SlotPilot's setup for other wiring, SlotPilot replaces it and race control says so. Check whether another program is meant to use the device, or whether the track profile fits how the device is wired. |
| **Stopping** | When SlotPilot stops in order or restarts, or the device is not in the track profile chosen next, SlotPilot ends the connection with `BYE` while its own setup is in force. The device switches its outputs off, ends the setup and goes back to its own operation. SlotPilot sets it up anew when it is back. |
| **Losing SlotPilot** | If SlotPilot is gone without stopping (a crash, or the connection gone for good), the device keeps its outputs as they are. A chaos button wired to the device switches them off in the device itself. |

> **Warning:** Wire the chaos buttons of a lane to the same device as its track power, so that they can switch it off when SlotPilot is gone.

A start button (see [Start buttons](../../race-control/track-profiles.md#start-buttons)) is set up as a plain input, not as a chaos input: pressing it never switches the device's outputs off, and SlotPilot decides what it starts. A ready button (see [Ready buttons](../../race-control/track-profiles.md#ready-buttons)) is a plain input too.

## When it does not connect

Race control shows a notice for each device that is not connected, with one of the messages below, and tries again every few seconds (see [In race control](several-devices.md#in-race-control)).

| Message | What to do |
|---|---|
| the serial port cannot be opened. | Check the port and that no other program uses it. |
| the service may not open the device. … | On Linux, add the service's user to the `dialout` group (`uucp` on Arch Linux); see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux). |
| the device cannot be reached at this address. | Check the address and that the device is on the network. |
| no device with this uid announces itself on the network. | Switch the device on and check that it is in the same network as SlotPilot. With the OSC firmware, wait up to two minutes after a connection over USB (see [A device does not show up on the network](osrp-devices-page.md#a-device-does-not-show-up-on-the-network)). |
| another device answered. | The device at this port or address has another uid than the track profile names. |
| Bluetooth is not available on this computer … | Switch Bluetooth on; on Linux check the `bluetooth` group; on macOS allow the permission. |
| the device refuses the connection, as it does when it is not paired with this computer … | Pair it in the operating system; if it was paired before, remove it there first and pair again. |
| no device with this uid answers over Bluetooth … | Switch it on and bring it closer. During a run SlotPilot does not search, it only reconnects where the device was. |
| the controller runs a firmware of an older OSRP … | Update it over USB with the firmware's own tool. |
| the wiring in the track profile does not fit the controller. | The track profile uses a pin the device does not have, or uses it in a way the pin cannot. |

The [connector log](../logs.md#connector-log) records everything said with the device, if you need to look closer.
