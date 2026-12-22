# Raspberry Pi GPIO

When SlotPilot runs on a Raspberry Pi, the Pi's own pins can be a device of the track: sensors, buttons, relays and lamps wired to its 40-pin header, without a controller in between. This page shows how you set it up and what to watch out for.

- It is meant for the Raspberry Pi 3, 4, 5 and Zero 2 W with a 64-bit system.
- Lap times are exact: the system stamps every change of an input the moment it happens.

## Setting it up

1. Install SlotPilot on the Raspberry Pi (see [Raspberry Pi](../installation/raspberry-pi.md)).
2. Give the service the right to use the pins: the user that runs it must be in the group `gpio`. Run `sudo usermod -aG gpio <user>`, then restart the service. Raspberry Pi OS puts its first user in that group, and the system service of the package is in it already.
3. On the track profile's **Devices** tab, add a device of the kind **Raspberry Pi GPIO** (see [Choosing a device in a track profile](../hardware.md#choosing-a-device-in-a-track-profile)). It needs no connection settings.
4. Wire the lanes to the pins and click **Save**.

> **Note:** The kind is offered only when the service runs on a Raspberry Pi. A track profile that has such a device can be edited anywhere, but only connected there. A track profile has at most one.

## Pins

- Pins are named by their GPIO (BCM) number, not by their place on the header. GPIO 2 to 27 can be used; GPIO 0 and 1 are not offered.
- A pin is either an input or an output.
- **Levels**: the pins take 3.3 V at most and can only drive a relay board or a transistor, never a relay coil or a lamp directly.
- Sensors, chaos buttons, start buttons and ready buttons are inputs alike (see [Start buttons](../../race-control/track-profiles.md#start-buttons) and [Ready buttons](../../race-control/track-profiles.md#ready-buttons)).
- **Pull resistors**: an input active when low is pulled up, one active when high is pulled down, so a plain contact to ground or to 3.3 V needs no resistor.
- **Pins with a second job**: use them only with that function switched off (`raspi-config`). The track profile editor warns when you use one.
  - GPIO 2 and 3: I2C, with a fixed pull-up, so as inputs only for contacts active when low;
  - GPIO 7 to 11: SPI;
  - GPIO 14 and 15: serial console.
- **Pins in use**: a pin that a driver or another program holds is reported with its number.

To find out which pin a sensor is on, use **Test connector** with the connector **Raspberry Pi GPIO**: there you can set up each pin as an input or an output and watch its level (see [Testing the wiring](../hardware.md#testing-the-wiring)).

## Safety

> **Warning:** Nothing watches over SlotPilot here. Keep a switch within reach that cuts the track power by hand.

- **No watchdog**: SlotPilot switches the outputs off when it connects, disconnects, stops, restarts or ends with an error it can still handle.
  - If it is killed (`kill -9`, out of memory) or the system hangs, nothing does: on Raspberry Pi OS a pin keeps its last level, so **the track power may stay on**. No resistor helps against that.
  - An OSRP device keeps its outputs too when SlotPilot is gone, but a chaos button wired to it switches them off in the device itself.
- **While the Pi starts**, until the service connects, the pins are inputs and only their pull resistors hold them.
  - Use a relay board that stays off while its input is open.
  - For safety, add a resistor (e.g. 10 kΩ) from each relay pin to the level that means off: to ground for relays that switch on at high, to 3.3 V for those that switch on at low.

## When it does not connect

Race control shows a notice for each device that is not connected, with one of the messages below, and tries again every few seconds (see [In race control](several-devices.md#in-race-control)).

| Message | What to do |
|---|---|
| the service does not run on a Raspberry Pi, or its system shows no GPIO pins. | Run SlotPilot on the Raspberry Pi the track is wired to. |
| the service may not use the GPIO pins; its user must be in the group “gpio” … | Add the user to the group `gpio` and restart the service. |
| another program or a function of the Raspberry Pi (e.g. SPI, I2C or the serial console) already uses a pin of the wiring. | Switch that function off with `raspi-config`, or end the other program, or use another pin. |
