# Bepfe-Impulselektronik

The Bepfe-Impulselektronik is a box on a serial port with a light sensor and a track power relay for each of 2 to 8 lanes, and connectors for a start light. SlotPilot takes its lap times, switches its relays and shows the countdown on its start light. This page shows how you connect it, set up the track profile, and what it cannot do.

> **Not tried on a real box yet.** SlotPilot was built against a simulated box only, so some of what this page says is what we expect, not what we saw. If you have a box, [tell us how it goes](#if-you-have-a-box).

## Connecting it

The box needs an RS-232 port: one of the computer's own, or a USB to RS-232 adapter. An adapter with TTL levels does not fit. There is no speed or other setting of the port to choose, only its name:

- **Windows**: e.g. `COM3`.
- **Linux**: e.g. `/dev/ttyUSB0` for an adapter or `/dev/ttyS0` for a port of the computer. For an adapter, prefer the name under `/dev/serial/by-id` (see [Serial ports](../hardware.md#serial-ports)).

On Linux the service needs access to the port, as for every device on a serial port: see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux).

## Setting it up in a track profile

1. Add a device of the kind **Bepfe-Impulselektronik** on the track profile's **Devices** tab, as [Hardware](../hardware.md#choosing-a-device-in-a-track-profile) describes, and fill in its **Port**.
2. Choose how its **Relays** switch: **Standard (each by itself)** or **Classic (off only all together)**. The box does not say which it is; [find out with the connector test](#finding-the-right-relay-setting).
3. Choose the **Start light** plugged into the box's own connectors: **None**, **5 reds**, **4 reds and a green** or **1 red and a green**.
4. Make it the **Main device** if it times the laps, see [As a second device](#as-a-second-device).
5. On the **Lanes** tab, wire the lanes: **inputs 1 to 8 are the light sensors, outputs 1 to 8 the track power relays**. Set where the cars refuel, see [Refuelling](#refuelling).
6. Click **Save**.

### Finding the right relay setting

The connector test switches single relays, so you can hear or see which setting fits. Take the cars off the track first.

1. Click the test button (**Test …**) in the device's row, or open **Test connector** and choose the kind and the port.
2. Leave **Relays** on **Standard (each by itself)** and click **Connect**.
3. Switch several outputs on with **Toggle** (the power symbol), one after the other, then one of them off again.
4. If each relay follows its button and the others stay as they are, the setting is right.
5. If not, click **Disconnect**, choose **Classic (off only all together)**, connect again and repeat. With this setting the other relays may click briefly when one goes off.
6. Choose the setting that worked in the track profile and save it.

Then drive a car past each light sensor, or cover it for a moment: its input goes high for half a second, and the log lists it.

## What works

- **Lap times** from the box's own clock, when it is the main device.
- **Track power per lane**: chaos and pauses switch it off, as on any track.
- **Light sensors that no lane needs at start/finish** can be timing points, the two sensors of a speed trap, or the entry and exit of a refuel zone.
- **The start light** at the box's own connectors, see [Start light](#start-light).

### Start light

The box's start light shows the start modes of its type (see [Lamps at the track](../../race-control/start-lights.md#lamps-at-the-track)):

| Start light | Counts down |
|---|---|
| **5 reds** | the **Five-light start** |
| **4 reds and a green** | the **Five-light start**; the fourth red stays on for the fifth |
| **1 red and a green** | the **Traffic light** |

In the other start modes its reds stay dark. It has no yellow, so it does not show a pause.

SlotPilot switches only the reds; a green is up to the box, and we do not know when it lights it: a light with a green may show it in setup or during a pause too. **Do not take that green for a start**; what counts is race control and the race views.

Start light lamps cannot be wired to the box's relays. An [LED start light](adalight.md) or lamps at another device work beside it.

## Known limits

- **With Classic, the other lanes lose power for a moment** whenever a single lane is switched off while others stay on. By calculation this is up to about 25 ms with 8 lanes; it is not measured.
- **No buttons on the box**: its inputs take no chaos, start or ready buttons, and the box's own chaos button is not evaluated. Call chaos in race control, on a [phone](../../race-control/race-views.md#the-chaos-button) or with a button at another device.
- **The bridge switch** feeds the track past the relays. While it is on, neither a pause nor chaos stops the cars. Race control then warns: "its bridge switch is on, so SlotPilot cannot switch the track power off". Switch it off before a race.
- **All relays go off when SlotPilot connects**, also in the connector test. After that they follow the race.

> **Warning:** The relays stay as they were when the connection is lost or SlotPilot ends, so the cars may keep driving. Keep a way to cut the track power by hand.

### Refuelling

The box only reports that a car passes a light sensor, not how long it stands there. So refuelling **over the start/finish sensor** or **over a refuel sensor of its own** does not work with its sensors. For each lane, choose one of these as **Refuelling** in the track profile:

- **In a refuel zone (entry and exit sensor)**, with two more light sensors of the box for that lane. With start/finish that makes three per lane, so a box with 8 sensors has enough for two such lanes.
- **Not at all**.

A refuel sensor at another device works as usual.

### As a second device

The box can also stand beside another main device, for example only for its relays. Its clock cannot be matched to the main device's then: its times count from when they arrive at the computer and are less exact. So make it the main device if it times the laps. See [Clock matching](several-devices.md#clock-matching).

## When it does not connect

Race control shows a notice with one of the messages below and tries again every few seconds. If the box says nothing for 3 s during a race, the connection counts as lost; the run pauses if it is the main device or set to **Pause the run**.

| Message | What to do |
|---|---|
| the serial port cannot be opened. | Check the port name, that the adapter is plugged in, and that no other program has the port open. |
| the service may not open the device. … | On Linux, add the service's user to the `dialout` group (`uucp` on Arch Linux); see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux). |
| the controller does not answer. | Check that the box has power, the cable, and that it is the right port. |
| the wiring in the track profile does not fit the controller. | The track profile uses a light sensor or relay the box does not have, for example lane 5 on a box for 4 lanes. |

## If you have a box

Your report helps us most, also if everything worked:

1. Open **Test connector**, choose the kind, port and settings, tick **Log raw bytes** and click **Connect**.
2. Pass each light sensor, switch each relay, press the box's chaos button, and switch its bridge on and off again.
3. Click **Download log**.
4. Fill in a [hardware report](https://github.com/element54/slotpilot/issues/new?template=hardware_report.yml) with the log. Say how many lanes the box has, which **Relays** setting fits, when a green lamp comes on, and what the relays do when the cable is pulled.

## Independence from Bepfe

SlotPilot is an independent project, not affiliated with or endorsed by Bepfe. Bepfe is a name of its owner.
