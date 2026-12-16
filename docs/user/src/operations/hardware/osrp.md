# OSRP devices

## OSRP devices over Bluetooth LE

SlotPilot never pairs a device itself: pair it once in the operating system, then choose "OSRP (Bluetooth LE)" for a device on the track profile's devices tab, press **Search** and take the device by its uid (or type the uid). The search runs only when asked, for a few seconds, and never while a run is under way; it reads each device's uid from what the device advertises and connects to no device; a device that does not advertise its uid is listed as found but cannot be chosen, unless SlotPilot reached it before (then it is known by what it answered). The service then finds the device by its uid alone (never by its name or address), reconnects after a short break without the race noticing, and otherwise tries again every few seconds. Race control says what is wrong: Bluetooth not available, no device with the uid in range, or the device refusing the encrypted connection, which means it is not paired with this computer or its bond was cleared at the device.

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

  The service talks to BlueZ over D-Bus; a service running as a user without a desktop session needs to be in the `bluetooth` group (Debian, Raspberry Pi OS). `bluetoothctl info <address>` shows `Paired: yes` and `Bonded: yes` once it worked.
- **Linux with a desktop**: the Bluetooth settings, "add device", then the `OSRP …` entry.
- **Windows**: Settings → Bluetooth & devices → Add device → Bluetooth, then the `OSRP …` entry.
- **macOS**: the first connection asks for Bluetooth permission for the program (or the terminal it runs in); allow it under System Settings → Privacy & Security → Bluetooth. Bluetooth LE devices like this one often do not show in the Bluetooth settings; macOS then asks to pair when SlotPilot first connects, which needs the pairing window open at the device.

When the device's bond was cleared at the device (e.g. by holding a button, as its firmware documents), remove the device in the operating system too (`bluetoothctl remove <address>`, "Remove device" on Windows, "Forget this device" on macOS) and pair it again.
