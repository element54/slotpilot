# OSRP devices

OSRP (Open Slot Racing Protocol) is an open protocol between race software and the controller at the track. This page shows how you connect an OSRP device over USB, the network or Bluetooth LE, how you set it up on the **OSRP devices** page, and how you update its firmware from SlotPilot.

- The protocol is specified at [github.com/element54/osrp](https://github.com/element54/osrp). SlotPilot speaks the specification as of its commit `94d7838`.
- OSC (Open Slot Central) is an open firmware for it, for ESP32-C3 and ESP32-S3 boards (also the Waveshare ESP32-S3-ETH-8DI-8RO with Ethernet), the Raspberry Pi Pico 2 and Pico 2 W, and the Arduino Due: [github.com/element54/firmware-osc](https://github.com/element54/firmware-osc). See also [Firmware OSC](../../reference/firmware-osc.md).

## Connections

Choose one of three kinds for the device on the track profile's **Devices** tab (see [Choosing a device in a track profile](../hardware.md#choosing-a-device-in-a-track-profile)):

| Kind | Fields | Notes |
| --- | --- | --- |
| **OSRP (serial)** | **Port** | Over the USB cable. The only way to update the firmware. |
| **OSRP (network)** | **Find the device**: **On the network by its uid (recommended)** with its **uid**, or **At a fixed address** with **Address** and **TCP port** (default 7350) | Over Wi-Fi or a network cable. |
| **OSRP (Bluetooth LE)** | **uid** | Paired once in the operating system. |

The uid is the device's fixed id. A track profile always knows the device by it, so renaming the device or giving it another address changes nothing in the track profile.

An OSRP device names its pins itself, e.g. `DI1`. Once the device has been connected (with the track profile or on **Test connector**), the pin fields of the track profile editor list its pins with their names, and you can type a pin's number or its name. Until then, type the numbers.

## Over USB

1. Plug the device into the machine that runs SlotPilot.
2. Choose **OSRP (serial)** and pick its **Port** from the list. On Linux the name under `/dev/serial/by-id` stays the same when you plug boards in again (see [Serial ports](../hardware.md#serial-ports)).
3. On Linux the service needs the `dialout` group (see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux)).

## Over the network

The device has to be on your network first. With the OSC firmware, plug it in over USB, open it on the [OSRP devices page](#the-osrp-devices-page) and enter your Wi-Fi in its **Settings** tab (see [Settings on the device](#settings-on-the-device)). A board with a network cable needs nothing for a router that hands out addresses.

1. Choose **OSRP (network)**.
2. Under **Find the device**, keep **On the network by its uid (recommended)**. Open the list of the **uid** field: it shows the devices found on the network as name · uid · board, with their address and firmware below. Pick yours.
3. Click **Save**.

SlotPilot finds the device by its uid wherever it is on the network, also when its address changes. Choose **At a fixed address** only if the device cannot be found that way, e.g. in another network; the **Address** list offers the devices found as well, e.g. `osrp-7c1f0a93d2e4.local` or `192.168.1.20`.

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

  The service talks to BlueZ over D-Bus; a service running as a user without a desktop session needs to be in the `bluetooth` group (Debian, Raspberry Pi OS; see [Rights](../installation/linux.md#rights)). `bluetoothctl info <address>` shows `Paired: yes` and `Bonded: yes` once it worked.
- **Linux with a desktop**: the Bluetooth settings, "add device", then the `OSRP …` entry.
- **Windows**: Settings → Bluetooth & devices → Add device → Bluetooth, then the `OSRP …` entry.
- **macOS**: the first connection asks for Bluetooth permission for the program (or the terminal it runs in); allow it under System Settings → Privacy & Security → Bluetooth. Bluetooth LE devices like this one often do not show in the Bluetooth settings; macOS then asks to pair when SlotPilot first connects, which needs the pairing window open at the device.

When the device's bond was cleared at the device (e.g. by holding a button, as its firmware documents), remove the device in the operating system too (`bluetoothctl remove <address>`, "Remove device" on Windows, "Forget this device" on macOS) and pair it again.

### Choosing the device

1. Choose **OSRP (Bluetooth LE)** for a device on the track profile's **Devices** tab.
2. Open the list of the **uid** field and pick **Search for devices nearby**. The search takes a few seconds.
3. Pick your device from **Devices nearby (Bluetooth LE)**, or type its uid.
4. Click **Save**.

The search runs only when you ask for it, never during a run, and connects to no device: it reads each device's uid from what the device advertises. A device that SlotPilot reached before is also known by what it answered then. A device that advertises no uid is listed below the field but cannot be chosen.

The service then finds the device by its uid alone, never by its name or address. After a short break it reconnects without the race noticing; otherwise it tries again every few seconds.

## What SlotPilot does with the device

- **Connecting**: SlotPilot greets the device, checks that it is the one the track profile names, and sets it up with the track profile's wiring: its pins, the outputs' off levels from the track profile, and its chaos inputs, which switch the outputs off in the device itself. Before the race begins, it switches every output off.
- **Reconnecting**: the device keeps its outputs and its setup when the connection breaks, so after a short break (a Wi-Fi drop, a moment out of Bluetooth range), after a crash of the service, or when another connection of SlotPilot's own took over, SlotPilot reconnects and the race goes on without noticing. It sets the device up anew only when its setup differs.
- **Another setup found**: if the device held the setup of another program, or SlotPilot's setup for other wiring, SlotPilot replaces it and race control says so. Check whether another program is meant to use the device, or whether the track profile fits how the device is wired.
- **Stopping**: when SlotPilot stops in order or restarts, or the device is not in the track profile chosen next, SlotPilot ends the connection with `BYE` while its own setup is in force: the device switches its outputs off, ends the setup and goes back to its own operation. SlotPilot sets it up anew when it is back.
- **Losing SlotPilot**: if SlotPilot is gone without stopping (a crash, or the connection gone for good), the device keeps its outputs as they are. A chaos button wired to the device switches them off in the device itself, so wire the chaos buttons of a lane to the same device as its track power.

## The OSRP devices page

Open **Admin** → **Tools** → **OSRP devices** (`/osrp-devices`, administrators only). The page lists every OSRP device:

1. the chosen track profile's devices first, marked as the track profile's device;
2. the devices found: USB serial ports, devices on the network and those of the last Bluetooth search (**Bluetooth search** starts one, **Search again** refreshes the list);
3. devices you entered by hand with **Connect by hand …**, e.g. one in another network. This browser keeps them; **Remove from the list** takes one off the list again.

The list connects to no device. A USB port shows what its USB chip says; whether an OSRP device answers there shows once you open it. Click **Open** to see a device. It has up to three tabs, each only if the device supports it:

- **Overview**: its **Name**, **uid**, **Board**, **Firmware**, **Protocol**, **Connection**, **Configuration** and **Capabilities**. **Rename** gives the device a name (at most 32 bytes, without quotes, backslashes and control characters); it announces itself with it on Wi-Fi and over Bluetooth LE. **Restart the controller** restarts it; SlotPilot then connects again.
- **Settings**: the settings the device describes, see below.
- **Firmware**: the firmware update, see below.

The track profile's devices are shown through the race's connection. Any other device gets a connection of its own while the page shows it, and SlotPilot leaves its setup as it is, so you can prepare a spare without touching your track.

> **Note:** Nothing can be changed during a run or while the start lights count down. A device that holds another program's setup is not restarted or updated.

<!-- screenshot: OSRP devices page, the list with a track profile's device and a device found on USB -->

## Settings on the device

The **Settings** tab shows the settings the device describes itself. Those of the OSC firmware are shown in your language, all others with the device's own names and explanations (in English). Change what you need and click **Save**; everything is saved together. Passwords are never shown: leave the field empty to keep the stored one. Some settings take effect only after a restart, which the page tells you.

The OSC firmware offers:

| Setting | What it does |
| --- | --- |
| **Radios** | Which radios the device uses: **Wi-Fi**, **Bluetooth LE**. USB always works. |
| **Wi-Fi network** | The network to join. Empty: the device opens a setup access point of its own. |
| **Wi-Fi password** | Empty for an open network, else 8 to 63 bytes. |
| **Fixed IP address** | For a network cable. Empty: the device gets its address from the router, or picks one itself without a router. |
| **Netmask** | Only used with a fixed IP address. |
| **Gateway** | Only used with a fixed IP address; empty for none. |

<!-- screenshot: OSRP device page, Settings tab with the radio settings -->

## Firmware update

A firmware update goes over USB only. The **Firmware** tab of a device reached otherwise asks you to connect it by its USB cable and open it on its serial port.

1. Get the firmware image (`.bin`) for your board, e.g. from the [OSC firmware](https://github.com/element54/firmware-osc).
2. Open the device on the **OSRP devices** page over USB, in setup, and go to **Firmware**.
3. Click **Choose firmware image …** and pick the file. The page shows its size, version and the board it is made for. The image is checked against the device first: an image made for another board, or for a firmware that does not speak this OSRP, is refused.
4. Click **Update firmware** and confirm.
5. Wait. The page shows the progress; if the connection breaks, the transfer begins again. The device checks the image, restarts with it and runs it on trial; SlotPilot keeps talking to it until the device keeps the new firmware, after a minute of a good connection. Leave it connected and powered; nothing starts meanwhile, and no update runs during a run.

When it is done the page says **Done** with the old and new firmware. If the new firmware does not start, the device goes back to the old one and the page says so: a device that comes back with its old firmware, or restarts during the trial, is reported as rolled back. A device still running the last update on trial takes another update only once it kept that one.

For the Arduino Due, choose the image made for updates (`due_update`); the other image can only be flashed by cable.

> **Note:** A device whose firmware speaks an older OSRP (one that still had sessions and keys) is not supported any more; SlotPilot recognises it and says so. Update it over USB with the firmware's own tool. Coming from a SlotPilot of that earlier OSRP, the device keys and sessions it kept are dropped when its database is brought up to date, and every OSRP device needs a firmware of the current OSRP, put on the same way.

<!-- screenshot: OSRP device page, Firmware tab while the device runs the new firmware on trial -->

## When it does not connect

Race control shows a notice for each device that is not connected, with one of the messages below, and tries again every few seconds (see [In race control](several-devices.md#in-race-control)).

| Message | What to do |
| --- | --- |
| the serial port cannot be opened. | Check the port and that no other program uses it. |
| the service may not open the device. … | On Linux, add the service's user to the `dialout` group; see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux). |
| the device cannot be reached at this address. | Check the address and that the device is on the network. |
| no device with this uid announces itself on the network. | Switch the device on and check that it is in the same network as SlotPilot. |
| another device answered. | The device at this port or address has another uid than the track profile names. |
| Bluetooth is not available on this computer … | Switch Bluetooth on; on Linux check the `bluetooth` group; on macOS allow the permission. |
| the device refuses the connection, as it does when it is not paired with this computer … | Pair it in the operating system; if it was paired before, remove it there first and pair again. |
| no device with this uid answers over Bluetooth … | Switch it on and bring it closer. During a run SlotPilot does not search, it only reconnects where the device was. |
| the controller runs a firmware of an older OSRP … | Update it over USB with the firmware's own tool. |
| the wiring in the track profile does not fit the controller. | The track profile uses a pin the device does not have, or uses it in a way the pin cannot. |

The [connector log](../logs.md#connector-log) records everything said with the device, if you need to look closer.
