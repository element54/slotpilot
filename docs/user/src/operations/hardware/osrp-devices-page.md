# The OSRP devices page

This page shows how you look after an OSRP device on the **OSRP devices** page: its name, its [settings](#settings-on-the-device) and its [firmware](#firmware-update).

Open **Admin** → **Track & devices** → **OSRP devices** (administrators only). The page lists every OSRP device:

1. the chosen track profile's devices first, marked as the track profile's device;
2. the devices found: USB serial ports, devices on the network and those of the last Bluetooth search (**Bluetooth search** starts one, **Search again** refreshes the list);
3. devices you entered by hand with **Connect by hand …**, e.g. one in another network. This browser keeps them; **Remove from the list** takes one off the list again.

The list connects to no device. A USB port shows what its USB chip says; whether an OSRP device answers there shows once you open it.

### A device does not show up on the network

A device with the OSC firmware switches Wi-Fi and Bluetooth LE off while SlotPilot is connected to it over USB or a network cable, and Bluetooth LE or Wi-Fi while it is connected over the other of the two. They come back about 30 seconds after that connection has ended. Other firmwares may do the same or not. To find such a device over Wi-Fi or Bluetooth LE:

1. Choose a track profile that does not use the device over USB or a network cable.
2. Do not open the device through its port on this page. If you did, leave its page: SlotPilot keeps that connection for about another minute.
3. Wait up to two minutes, then click **Search again** (or **Bluetooth search**).

The USB cable may stay plugged in to power the device. For Wi-Fi, the computer with SlotPilot and the device have to be in the same network.

### Opening a device

Click **Open** (the gear) or the device's row to see a device. It has up to three tabs, each only if the device supports it:

| Tab | What it holds |
|---|---|
| **Overview** | Its **Name**, **uid**, **Board**, **Firmware**, **Protocol**, **Connection**, **Configuration** and **Capabilities**, with **Rename** and **Restart the controller**. |
| **Settings** | The settings the device describes, see [Settings on the device](#settings-on-the-device). |
| **Firmware** | The firmware update, see [Firmware update](#firmware-update). |

On **Overview**:

- **Rename** (the text cursor beside the name) gives the device a name (at most 32 bytes, without quotes, backslashes and control characters). It announces itself with it on Wi-Fi and over Bluetooth LE. A device that cannot store a name says so.
- **Restart the controller** restarts it; SlotPilot then connects again.

The track profile's devices are shown through the race's connection. Any other device gets a connection of its own while the page shows it, and SlotPilot leaves its setup as it is. So you can prepare a spare without touching your track.

> **Note:** Nothing can be changed during a run or while the start lights count down. A device that holds another program's setup is not restarted or updated. While **Test connector** has the device, the page says so and shows it again once the test has ended.

![The OSRP devices page listing the chosen track profile's device "Track" on the network with its board, firmware and address, the button to open it beside it, and the buttons Search again, Bluetooth search and Connect by hand above.](../../images/operations/osrp-devices-list.png)

## Settings on the device

The **Settings** tab shows the settings the device describes itself. Those of the OSC firmware are shown in your language, all others with the device's own names and explanations (in English).

Change what you need and click **Save**; everything is saved together.

- Passwords are never shown: leave the field empty to keep the stored one.
- Some settings take effect only after a restart, which the page tells you.

The OSC firmware offers:

| Setting | What it does |
|---|---|
| **Radios** | Which radios the device uses: **Wi-Fi**, **Bluetooth LE**. USB always works. |
| **Wi-Fi network** | The network to join. Empty: the device opens a setup access point of its own. |
| **Wi-Fi password** | Empty for an open network, else 8 to 63 bytes. |
| **Fixed IP address** | For a network cable. Empty: the device gets its address from the router, or picks one itself without a router. |
| **Netmask** | Only used with a fixed IP address. |
| **Gateway** | Only used with a fixed IP address; empty for none. |

![The Settings tab of an OSRP device: Wi-Fi and Bluetooth LE ticked under Radios, a Wi-Fi network typed in and the password not set, each taking effect after a restart, and the Save button.](../../images/operations/osrp-device-settings.png)

## Firmware update

A firmware update goes over USB only. The **Firmware** tab of a device reached otherwise asks you to connect it by its USB cable and open it on its serial port.

1. Get the firmware image (`.bin`) for your board, e.g. from the [OSC firmware](../../reference/firmware-osc.md). For the Arduino Due, choose the image made for updates (`due_update`); the other image can only be flashed by cable.
2. Open the device on the **OSRP devices** page over USB, in setup, and go to **Firmware**.
3. Click **Choose firmware image …** and pick the file. The page shows its size, version and the board it is made for.
4. Click **Update firmware** and confirm.
5. Wait, and leave the device connected and powered, also while it restarts. The whole update takes several minutes, one of them for the trial.

The image is checked against the device first: an image made for another board, or for a firmware that does not speak this OSRP, is refused.

The page shows how the update stands:

| Step | What you see |
|---|---|
| **1 of 3**: sending the firmware | A progress bar with the percent and size sent and, after a few seconds, about how long it still takes. Then the device checks the firmware. |
| **2 of 3**: restarting | The device restarts with the new firmware. It is gone for a few seconds, which is expected. |
| **3 of 3**: the trial | A countdown until the device keeps the new firmware. |

You may leave the page or close the browser: the update goes on in SlotPilot. Open the device again, in any browser, to see how it stands.

While you wait:

- If the connection breaks, the transfer begins again.
- The device checks the image, restarts with it and runs it on trial. SlotPilot keeps talking to it until the device keeps the new firmware, after a minute of a good connection.
- Race control says that a firmware update runs, and nothing starts meanwhile. No update runs during a run.

When it is done the page says **Done** with the old and new firmware, and SlotPilot connects to the device again by itself.

If the new firmware does not start, the device goes back to the old one and the page says so. A device that comes back with its old firmware, or restarts during the trial, is reported as rolled back.

A device still running the last update on trial takes another update only once it kept that one.

> **Note:** A device whose firmware speaks an older OSRP (one that still had sessions and keys) is not supported any more; SlotPilot recognises it and says so. Update it over USB with the firmware's own tool.

Every OSRP device needs a firmware of the current OSRP, put on the same way.

![The Firmware tab of an OSRP device reached over the network: the firmware it runs and the largest image it takes, and the note to connect it by USB for an update.](../../images/operations/osrp-device-firmware.png)
