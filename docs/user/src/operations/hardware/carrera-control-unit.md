# Carrera Digital Control Unit

SlotPilot can time races on a Carrera Digital 124 or 132 track through its Control Unit (30352). The Control Unit times the laps of its cars, runs its own start lights and keeps the cars' fuel; SlotPilot takes its lap times, follows its start lights and its start key, and shows its fuel. This page shows how you connect it, set up the track profile, and what changes in a race.

> **Not tried on a real Control Unit yet.** SlotPilot was built against the published protocol and a simulated Control Unit only. Tell us how it goes on your track.

## Connecting it

The Control Unit is reached through the socket for the PC unit, in one of two ways:

- **Cable**: a USB to serial adapter with **TTL levels (5 V)**, at 19200 baud. Choose the kind **Carrera Digital Control Unit (cable)** and its **Port**.
- **Bluetooth LE**: through Carrera AppConnect (30369) plugged into that socket. Choose the kind **Carrera Digital Control Unit (Bluetooth LE)**. Leave **Bluetooth address** empty to take the first Control Unit found, or click **Search** and pick yours, which you need with two tracks in reach. No pairing is needed. AppConnect takes one connection at a time: close the Carrera app first.

> **Warning: wrong wiring destroys the Control Unit.** The socket carries 5 V logic levels. Connect only a USB to serial adapter with TTL levels. An RS-232 adapter (as on older PCs, with ±12 V) or a plug turned the wrong way round can destroy the Control Unit. If you are not sure about your adapter, use AppConnect.

On Linux the service needs access to the port, as for every device on a serial port: see [Access to the controller on Linux](../hardware.md#access-to-the-controller-on-linux).

## The track profile

1. On the track profile's **Devices** tab, switch the main device to one of the two Control Unit kinds and fill in its port or address (see [Choosing a device in a track profile](../hardware.md#choosing-a-device-in-a-track-profile)). A Control Unit is always the main device.
2. On the **Lanes** tab, keep as many lanes as cars race: lane 1 is car 1, up to 6 lanes. Cars 7 (the ghost car) and 8 (the pace car) are left out. The lanes have no sensors or relays.
3. If you have Check Lanes (30371), or a pit lane set up to report a timing point, give the lanes **Timing points**: up to two, the first for the Check Lane set to sector 1, the second for sector 2. The race views then show sector times.
4. On the **Buttons** tab, choose what the **Control Unit start key** does: **Chaos** (the default) or **Start**, see [The start key](#the-start-key).
5. Click **Save**.

The Control Unit times the lanes itself, so other devices of the same track profile cannot time them: they carry **buttons** (for example chaos buttons on an Arduino Due) and **start lights** (for example an [Adalight start light](adalight.md) that shows the Control Unit's countdown) only. A lane refuels at start/finish or nowhere; with the pit lane adapter it refuels in the pit lane, see [Fuel](#fuel).

## In a race

### Start lights

Every start of a race, heat, mini race or qualifying run, and every resume after a pause, counts down on the **Control Unit's own start lights**: SlotPilot presses its start key twice (all reds, then the countdown) and the race begins when its lights go out. The race views show the countdown as five-light start lights. Practice starts at once and resumes with the countdown.

The race profile's start modes have no effect on a Control Unit, nor do resuming without start lights, the Le Mans start and the track power during the countdown; the race profile editor hides them while the chosen track runs on a Control Unit, and keeps them for other tracks.

A **false start** is called off and counted down again, without a penalty: the Control Unit does not tell which car moved. The race views announce "False start. The start lights count down again". Race control can still give a penalty by hand.

### Pause and resume

A pause, from race control, a chaos button or switch, or the phone, presses the Control Unit's start key: every car stops at once and all reds light up. Resuming always counts down on the Control Unit.

### The start key

The Control Unit's start key acts on the cars at once, whatever SlotPilot does: pressed while the cars drive it stops them all, pressed again it starts the countdown. SlotPilot follows it:

| Pressed | Chaos (default) | Start |
|---|---|---|
| during a run or a countdown | pauses as a chaos button does; a countdown is called off | pauses as race control's **Pause** |
| in a pause | resumes when the Control Unit's lights go out | the same |
| in setup or between heats and qualifying runs | nothing: the Control Unit stops and releases the cars by itself | starts the run, counting down on the Control Unit |
| after the end | nothing | nothing, and race control is told why |

A resume or start by the key is refused as race control's would be, for example while a device is missing; the cars then stay stopped.

### No single lane switched off

A Control Unit stops all cars at once and cannot switch off a single lane. So on a Control Unit:

- a pursuit race starts everyone together;
- **Lane off at the finish** and switching off the lanes of those knocked out have no effect.

### Fuel

What the fuel switch of the Control Unit says when a run begins decides the run's fuel:

- **ON** or **REAL**: the Control Unit keeps the fuel. Its fuel levels show in the race views as SlotPilot's tank (its 15 steps as 0 to 100 %), and the race profile's own fuel is off for the run. The Control Unit only reports fuel with its pit lane adapter (Pit Lane 30356 or the Pit Stop Adapter Unit 30361) connected.
- **OFF**: the race profile's fuel, as on any track.

With the pit lane adapter connected, the cars stop in its pit lane: a stop there counts as a pit stop, as long as the race profile's shortest stand, and is where they refuel, change tires and serve a stop-and-go penalty.

A run keeps its fuel until it ends, also when someone flips the switch during the run: race control then shows a warning until the switch is back. Race control always shows which fuel applies.

### What else SlotPilot sends the Control Unit

- Before each start it resets the Control Unit's timer. The Control Unit then also clears its pit lane flags and fills the tanks, unless its lights are on at that moment.
- During a run it tells the Control Unit to ignore the cars without a driver in that run.

The position tower and the lap counter display are not driven by SlotPilot yet.

## Testing it

- **Test track profile** shows the Control Unit's firmware, its start lights, its fuel switch and whether a pit lane adapter is connected.
- **Test connector** connects it on its own and logs what it reports: passes, timing points, the start key, the start lights, fuel and the pit lane, and with **Raw bytes** what goes over the cable.

## Independence from Carrera

SlotPilot is an independent project, not affiliated with or endorsed by Carrera. Carrera is a trademark of its owner.
