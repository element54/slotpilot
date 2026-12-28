# Several devices per track profile

A track can be wired to more than one device: for example a controller with the lap sensors, a relay board for the track power and an LED start light. This page shows how SlotPilot works with several devices, how it keeps their times in step, and what happens when one fails.

In short: one device is the **Main device** and keeps the race clock; for each other device you choose whether its failure pauses the run or only warns.

## How it works

Every device in the track profile is connected on its own, and race control shows the state of each one. Every sensor, relay, button and lamp in the track profile names the device it is on.

- A track profile has 1 to 16 devices.
- **Exactly one is the main device.** Its clock is the race clock. It needs a clock of its own, so an LED start light cannot be the main device.
- At most one simulator and at most one **Raspberry Pi GPIO** device.
- No two devices may share a connection: the same serial port, the same Cockpit-XP USB-Box, the same OSRP device.
- All devices together have at most 16 start lights.

## Wiring across devices

In the track profile editor every pin field is a device · pin field. Type e.g. `Due · 3`, `Due · D8` or `ESP32 · DI1`, or pick from the list, which holds the pins of every device. To have the list show exactly what each device has, click **Read pins** in its row on the **Devices** tab (see [Reading a device's pins](../../race-control/track-profiles.md#reading-a-devices-pins)).

A pin typed alone stays on the field's device. With a single device it is a plain pin field.

- Sensors that time laps (start/finish, refuel points, timing points, speed traps) may be on any device, e.g. each timing point of a lane on another one.
- A speed trap's two sensors must be on one device, and so must a refuel zone's entry and exit.
- A lane's chaos button and its track power should be on the same device: only within one device can a chaos button switch the power off in hardware. The editor warns otherwise.

**Pin use**, below each device on the **Devices** tab, lists every pin the track profile uses on that device and what for. It flags outputs used twice, and marks an input with several uses as allowed but worth a check (see [One input for several things](../../race-control/track-profiles.md#one-input-for-several-things)); a power relay that lanes share is listed once with its lanes, not flagged (see [A relay for several lanes](../../race-control/track-profiles.md#a-relay-for-several-lanes)).

## Main device and On failure

On the **Devices** tab, mark the **Main device** and choose for every other device what happens **On failure**, when its connection is lost during a run:

| On failure | What happens |
|---|---|
| **Pause the run** | The run pauses, as it does when the main device fails. It cannot be resumed until the device is back. |
| **Only warn** | The run goes on without the device. The loss is written to the run's event log, naming the device. |

Which to choose:

- When the main device fails, the run always pauses.
- A device that switches lane power must pause the run.
- **Only warn** suits a device that carries only timing points, speed trap sensors or start lamps: the race stays fair without them, and the start lights on screen go on.
- A new device starts with **Pause the run**, an LED start light with **Only warn**.

The editor warns when a device with chaos inputs only warns.

## Clock matching

Every device has its own clock. SlotPilot matches every other device's clock to the main device's and puts their times on the race clock. So a timing point on one device and the start/finish sensor on another give exact sector times.

What you see in race control and on **Test track profile**, per device:

- **Matching clock …**: for a few seconds after a device connects. Until then, what it reports counts as of when it arrives. A run does not start while a connected device with timing inputs is still matching its clock.
- **Clock matched**, with how closely, e.g. ±2 ms. Above ±5 ms race control warns that the device's times are only that exact.
- **Clock not matched**: the device or the main device gives no samples to match with. Its times count as they arrive. This does not hold back the start.

How closely a clock is matched depends on the device:

| Device | Matched |
|---|---|
| Simulator | exactly |
| Cockpit-XP Arduino Due | continuously |
| OSRP device | at least once a second |
| Cockpit-XP USB-Box that is not the main device | only to about ±30 ms, which the track profile editor warns of |
| Bepfe-Impulselektronik that is not the main device | not matched: its times count as they arrive |

> **Note:** A timing point reported only after the car's next pass at start/finish is not counted.

## In race control

Race control shows a status dot per device at the top of the page; point at one or click it to see its state. For every device that is not connected, a notice says why, and SlotPilot tries again every few seconds.

A run starts only while:

- the main device and every device that pauses the run are connected and not under test;
- no connected device with timing inputs is still matching its clock.

Otherwise race control names the devices it waits for: "A run cannot start until these devices are connected: …".

Devices that only warn and are not connected are named too ("Not connected, the run goes on without them: …"), but they do not hold the start.

## When a device fails during a run

- **The main device, or a device set to Pause the run**: the run pauses at the time last seen from the device, and the displays announce "Connection to the controller lost". Once the device is back, race control resumes as after any pause.
- **A device set to Only warn**: the run goes on. Whatever was on it (timing points, a speed trap, start lamps) is missing until it is back; the loss is in the run's event log.
- A chaos switch on a lost device stays on, holding the start, until the device is back.
- A short break is not a lost connection yet: SlotPilot reconnects to an OSRP device, or to a Carrera Digital Control Unit over Bluetooth LE, on its own.
  - The run goes on. Race control sees "Connection interrupted, reconnecting …" with the device's name if there are several, and its dot at the top turns yellow. The race views show and announce nothing.
  - An OSRP device keeps the passes made meanwhile, and they are added once it is back.
  - Only if the device does not come back in time, for OSRP about 13 s after it was last heard, does the connection count as lost, as above.
  - The event log has "connection interrupted" and "connection restored".

> **Warning:** No device switches its outputs off on its own when its connection is lost. Keep a way to cut the track power by hand.
>
> - A Cockpit-XP relay board keeps its relays as they were.
> - A Bepfe-Impulselektronik keeps its relays as they were.
> - An OSRP device keeps its outputs until a chaos input wired to it fires.
> - The Raspberry Pi's pins keep their levels if SlotPilot is killed.

## Changing the track profile

When race control chooses another track profile in setup, devices that are the same in both keep their connection; the others are connected anew or let go.

Simulated passes, chaos buttons, the start button and the ready buttons from the keyboard work only while the simulator is the main device.
