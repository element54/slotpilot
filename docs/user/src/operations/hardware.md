# Hardware

This chapter helps you connect your track to SlotPilot.

- [Supported devices](#supported-devices): what you can connect, and how far each is tested
- [Choosing a device in a track profile](#choosing-a-device-in-a-track-profile)
- [Access to the controller on Linux](#access-to-the-controller-on-linux): the rights the service needs
- [Testing the wiring](#testing-the-wiring) before the first race
- [Independence from the manufacturers](#independence-from-the-manufacturers)

## Supported devices

A track profile lists the devices your track is wired to. Each device has a kind, which you pick from the list **Kind of the new device** when you add it:

| Kind | What it is | More |
|---|---|---|
| **Simulator (no hardware)** | Passes from keys on the **Race** page in race control. Lets you try everything without a track. | [Your first race with the simulator](../getting-started/first-race.md) |
| **Cockpit-XP Arduino Due** | An Arduino Due with its original firmware, over USB serial. | [Cockpit-XP controllers](hardware/cockpit-xp.md) |
| **Cockpit-XP USB-Box** | A box over USB, with its original firmware. | [Cockpit-XP controllers](hardware/cockpit-xp.md) |
| **OSRP (serial)** | A device that speaks the open OSRP protocol, on a USB serial port. | [OSRP devices](hardware/osrp.md) |
| **OSRP (network)** | An OSRP device over Wi-Fi or a network cable. | [OSRP devices](hardware/osrp.md) |
| **OSRP (Bluetooth LE)** | An OSRP device over Bluetooth LE. | [OSRP devices](hardware/osrp.md) |
| **Raspberry Pi GPIO** | The pins of the Raspberry Pi SlotPilot runs on, without a controller in between. | [Raspberry Pi GPIO](hardware/raspberry-pi-gpio.md) |
| **LED start light (Adalight, WLED)** | An LED strip or matrix that shows the start lights. | [Adalight start lights](hardware/adalight.md) |
| **Carrera Digital Control Unit (cable)** | The Control Unit of a Carrera Digital 124/132 track, on a USB to serial adapter with TTL levels at its PC unit socket. | [Carrera Digital Control Unit](hardware/carrera-control-unit.md) |
| **Carrera Digital Control Unit (Bluetooth LE)** | The same through Carrera AppConnect. | [Carrera Digital Control Unit](hardware/carrera-control-unit.md) |
| **Bepfe-Impulselektronik** | A box with a light sensor and a track power relay for each of 2 to 8 lanes, on an RS-232 port or a USB adapter. | [Bepfe-Impulselektronik](hardware/bepfe.md) |

A track profile can have several devices, for example a controller with the lap sensors and a relay board for the track power. See [Several devices per track profile](hardware/several-devices.md).

Lap times come from the device's own timestamps, to the millisecond, never from when a message reaches the computer or from a browser's clock. Only the Raspberry Pi's own pins are stamped by the Linux kernel, the moment they change.

### How far each device is tested

| Kind | Tested so far |
|---|---|
| **Cockpit-XP Arduino Due** | Against an emulator, not yet on a real track. |
| **Cockpit-XP USB-Box** | On a real box on Linux: the connector test and an evening of races with refuelling and chaos. On Windows at the track too, installed with the installer and run from the tray. macOS is still to come. |
| **OSRP** | On a real board, the OSC firmware on a Waveshare ESP32-S3-ETH-8DI-8RO, on Linux: the connector test, races over USB and Wi-Fi, chaos, start and ready buttons, a pulled USB cable and a lost network during a race, and firmware updates. Not yet with the current version of OSRP: Bluetooth LE (an earlier version was tested with it), a long race, and the return to the old firmware after an update that was broken off. Other boards are still to come. |
| **Raspberry Pi GPIO** | With fake pins, not yet on a real Raspberry Pi. |
| **LED start light** | Not yet on real hardware. |
| **Carrera Digital Control Unit** | Against the published protocol and a simulated Control Unit, not yet on a real one. |
| **Bepfe-Impulselektronik** | Against a simulated box, not yet on a real one. |

## Choosing a device in a track profile

Only administrators edit track profiles.

1. Open **Admin** → **Track & devices** → **Track profiles** and open the track profile.
2. Go to the **Devices** tab.
3. Under **Add device**, choose the **Kind of the new device**, type a **Name of the new device** (e.g. `Due` or `Relays`) and click **Add device**.
4. Click the settings button of the device's row (**Show the settings of …**). Fill in its connection: the port, the box number, the network address or the uid, as its kind asks. A Bepfe-Impulselektronik also asks for its relays and its start light.
5. Click **Read pins** in the row, where it is offered, so the pin fields know what the device has.
6. Mark one device as the **Main device** and choose what happens **On failure**.
7. Wire the lanes in the **Lanes** tab: every sensor, relay and button names the device it is on and its pin. The pin fields offer the pins the device has.
8. Click **Save**.

The [Track profiles](../race-control/track-profiles.md) page explains the lanes, sensors and relays in detail.

![The Devices tab of a track profile with two devices, an OSRP device on USB as the main device and an LED start light, and the settings of the first below the table.](../images/operations/hardware-devices.png)

### Serial ports

The **Port** field lets you type a port or pick one from the ports the service finds.

- **Linux**: it offers each USB port twice, under its kernel name (e.g. `/dev/ttyACM0`) and, right below it, under its link in `/dev/serial/by-id` (e.g. `/dev/serial/by-id/usb-Raspberry_Pi_Pico_E6614103E7-if00`). Choose the by-id name for a track profile: it stays the same, while the kernel name can change when boards are plugged in again or in another order.
- **Windows**: a port is called e.g. `COM3`.

A USB to RS-232 adapter, e.g. for a Bepfe-Impulselektronik, shows up like any other USB port, on Linux e.g. as `/dev/ttyUSB0`.

## Access to the controller on Linux

The service needs the rights to open the controller.

**Cockpit-XP Arduino Due, an OSRP device on a serial port, an LED start light, a Carrera Digital Control Unit on its cable or a Bepfe-Impulselektronik**: add the user that runs the service to the `dialout` group (`uucp` on Arch Linux), e.g. `sudo usermod -aG dialout $USER`, and log in again. Without it, race control says that the service may not open the device.

**Cockpit-XP USB-Box**: it needs a udev rule. The Debian and Arch packages bring it, and set up the rights of the [system service](installation/linux.md#as-a-system-service-without-a-desktop). Otherwise install it yourself:

1. Save this rule, e.g. as `/etc/udev/rules.d/70-slotpilot.rules`:

   ```
   SUBSYSTEM=="usb", ATTR{idVendor}=="04d8", ATTR{idProduct}=="0f01", MODE="0660", GROUP="plugdev", TAG+="uaccess"
   ```

2. Run `sudo udevadm control --reload`.
3. Plug the box in again.

`TAG+="uaccess"` lets the user logged in at the computer open it. A service that runs as another user, e.g. on a Raspberry Pi without a desktop, needs to be in the group the rule names: `plugdev` on Debian and Raspberry Pi OS; elsewhere pick a group that user belongs to.

Without the rule, race control says that the service may not open the device.

The Raspberry Pi's pins and Bluetooth LE need groups of their own: see [Raspberry Pi GPIO](hardware/raspberry-pi-gpio.md) and [OSRP devices](hardware/osrp.md#osrp-devices-over-bluetooth-le). Which groups the system service is in is listed under [Rights](installation/linux.md#rights).

## Testing the wiring

Two pages under **Admin** → **Track & devices** let administrators check the hardware before a race:

- **Test track profile** shows the wiring of the chosen track profile live.
- **Test connector** connects a single device by hand.

### Test track profile

This page shows the track profile chosen in setup, with a section per device. The main device's section is open at first; open and close the others as you need.

Each device section shows:

- whether the device is connected, its kind, board and firmware, and **Can do**: what it can switch and report (track power, start lights, timing points, refuel points, chaos buttons and so on);
- its **Device clock** and how closely it is matched to the main device's (see [Several devices per track profile](hardware/several-devices.md#clock-matching));
- **Pin use**: each pin the track profile uses, what for, and its **Level**;
- **Inputs** and **Outputs** with their levels: H is high, L is low.

In **Inputs** and **Outputs**, a blue border marks a pin the track profile uses (hover over it to see what for). A red border marks one it does not use that changed anyway. Such inputs are also listed; **Reset** clears the list.

Below the devices, each lane shows its **Start/finish sensor** (occupied or free), its **Chaos button** (pressed or not), its refuel inputs, timing points and speed trap, and its **Track power relay**.

To test a relay, click **Switch on** or **Switch off** beside it. This works only in setup and while the relay's device is connected; the start hands the track power back to the race. A relay that several lanes share switches all of them, and each of those lanes says which lanes share it.

**Start lights** lists the lamps wired to outputs and whether each is on, in the order of the light's type: five-light start lights red 1 to 5, green, yellow; a traffic light red, yellow, green; a drag tree amber 1 to 3, green, red. An LED start light has a button for each lamp of its type to light it alone: see [Adalight start lights](hardware/adalight.md#testing-a-lamp).

**Time until a pass shows** measures, for each open display, how long a pass takes from the controller to the screen:

1. Tick **Measuring on**.
2. Drive or, with the simulator, press **1** to **8** in race control.

Above 200 ms the page marks the display ("Over 200 ms") and the log warns. Measuring is off again after a restart of the service.

![The Test track profile page with the section of its OSRP device open: what it is and can do, its clock, the pins the track profile uses with their levels, and its inputs and outputs; below, the lanes with their sensors, lane 2's occupied, and their track power relays.](../images/operations/osrp-track-test.png)

### Test connector

This page connects one device with settings you type in and logs every change of level with the controller's time. Use it to find out which input a sensor is on before you write the track profile, or to check a new device.

It works in setup only. Passes and chaos buttons are tested on **Test track profile**, since this page knows no lanes.

1. Open **Admin** → **Track & devices** → **Test connector**. Or click the test button (**Test …**) in a device's row on the track profile's **Devices** tab: it opens the page in a new tab with that device's settings.
2. Choose the **Connector** and fill in its fields.
3. Tick **Log raw bytes** if you want the bytes in the log too.
4. Click **Connect**.

Once connected, the page shows the board, its inputs and outputs and its clock, and the **Pins** table with each pin's **Level**:

- **Switching outputs**: click **Toggle** (the power symbol) in an output's row to switch it. While you set outputs directly, the test sets all of them; **Hand outputs back** ends that.
- **Setting up pins**: the pins of an OSRP device and of the Raspberry Pi can each be set up as an **Input** (with a **Pull resistor**: **None**, **Pull-up** or **Pull-down**), an **Output** or **Off**. Click **Apply setup**; the test reconnects briefly for that. The pins of a Cockpit-XP controller and of a Bepfe-Impulselektronik are fixed.

The **Log** lists every input change, the outputs set and, if ticked, the raw bytes. **Follow** keeps the newest line in view, **Clear** empties it, and **Download log** saves it as a text file.

Click **Disconnect** when you are done.

> **Warning:** A test of a device the chosen track profile uses takes that device away from the race:
>
> - The service drops its own connection and connects again after the test.
> - Race control shows the device as under test.
> - No run starts while the main device or a device that pauses the run is tested.
>
> A test that no page asks about for 30 s ends by itself.

An LED start light has no inputs or outputs, so it cannot be tested here.

![The Test connector page with an OSRP device on the network connected: the pins table with two pins set up as outputs and the buttons to switch them, and the log with the passes on three inputs and an output switched.](../images/operations/osrp-connector-test.png)

## Independence from the manufacturers

SlotPilot is an independent project, not affiliated with or endorsed by the manufacturers of the devices it supports. Product names and trademarks belong to their owners.
