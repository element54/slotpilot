# Track profiles

This page helps you describe your track to SlotPilot: its lanes, the devices it is wired to, where its sensors are, where cars refuel, and its logo.

- [Managing track profiles](#managing-track-profiles): the list and the editor.
- The editor's tabs: [General](#general), [Devices](#devices), [Lanes](#lanes) (with [Wiring](#wiring), [Refuel point](#refuel-point), [Timing points and speed trap](#timing-points-and-speed-trap)), [Buttons](#buttons) (with [Chaos buttons and switches](#chaos-buttons-and-switches), [Start buttons](#start-buttons), [Ready buttons](#ready-buttons)) and [Start lights](#start-lights).
- [Track logo](#track-logo) and [Export and import](#export-and-import).

## What a track profile is

A track profile holds everything about the track itself, and nothing about the rules of a race (those are in the [race profile](race-profiles.md)):

- the lanes, with name, colour, minimum lap time and lap length;
- the devices the track is wired to, e.g. a controller with the lap sensors and a relay board for the track power;
- for each lane its start/finish sensor and track power relay, and where it refuels; if you have them, its timing points and speed trap;
- the buttons at the track: chaos buttons and switches, of one lane, of several or of none, start buttons and the lanes' ready buttons;
- start lights at the devices;
- the track's logo.

Race control chooses the track profile on the **Race** page under **Track profile**, in setup.

A fresh installation has the track profile **2 lanes** on the simulator (see [Your first race with the simulator](../getting-started/first-race.md#the-default-profiles)). With the simulator, keys in race control stand in for the sensors, refuel points, timing points and chaos buttons: see [Drive the simulator](../getting-started/first-race.md#drive-the-simulator).

> **Note:** Track profiles are JSON files in the folder `tracks` of the [data folder](../operations/installation.md#where-the-data-is), one file per profile. The JSON Schema `schemas/slotpilot.track.v2.schema.json` in SlotPilot's source describes them. You can edit them by hand too; click **Reload profiles** on the **Race** page afterwards.

## Managing track profiles

Only administrators edit track profiles, under **Admin** → **Track & devices** → **Track profiles**. The list shows each profile's logo, lane colours, **Name**, **File**, **Lanes** and **Devices**.

| Button | What it does |
|---|---|
| **New track profile** | Opens the editor with two lanes and the simulator. |
| **Edit** | Opens a profile in the editor; so does a click on its row. |
| **Copy** | Opens a copy named "… (copy)", with the logo, which you save as a new profile. |
| **Delete** | Removes a profile, with its logo. |
| **Download**, **Import files…** | See [Export and import](#export-and-import). |

Changes apply at once before the start; during a run, once race control is back in setup.

The editor has the tabs **General**, **Devices**, **Lanes**, **Buttons** and **Start lights**. Click **Save** when you are done.

Below the tabs the editor lists two kinds of message:

- what is wrong, which you fix before saving;
- warnings, which you may save anyway.

> **Note:** **Buttons** and **Start lights** show only with a device that can carry them: a Cockpit-XP controller, an OSRP device or the Raspberry Pi's own pins. Besides:
>
> - With a Carrera Digital Control Unit as the main device, **Buttons** shows for its start key, but not **Start lights**.
> - With an LED start light, **Start lights** shows, but not **Buttons**.
> - With a Bepfe-Impulselektronik, **Buttons** does not show, and **Start lights** only once a start light is chosen in the device's settings.

![The track profile editor on the General tab, with the name, the grid, the marks per lap, the notice for bouncing sensors and the logo.](../images/race-control/track-profile-general.png)

## General

| Setting | What it does | Default |
|---|---|---|
| **Name** | The name in lists and in race control. | – |
| **Grid** | Where the cars stand at the start. **Past the line (the first pass completes lap 1)**, or **Before the line (the first pass starts timing)**. | **Past the line** |
| **Marks per lap** | For the [metre lap](practice-qualifying-race.md#the-metre-lap): how many marks a lap has along the track, from 0 at the finish line to one less, at most 100,000. With 150 marks, 123 laps and 47 marks read "123,047", and race control cannot enter more than 149. Results keep the number they were driven with. | empty: shown as entered ("123,47"), any number is taken |
| **Bouncing sensors** | Race control is told when more passes of a lane than **Notice after more than … rejected passes** are rejected as too fast **within … laps**. A pass is too fast when it comes sooner than the lane's minimum lap time. Race profiles can turn the notice off. | 2 passes within 5 laps |
| **Logo** | The track's logo, see [Track logo](#track-logo). | none |

## Devices

The **Devices** tab lists the devices the track is wired to, from 1 to 16.

- One of them is the **Main device**, whose clock times the race.
- For every other device you choose what happens **On failure** during a run: **Pause the run** or **Only warn**.
- A Carrera Digital Control Unit can only be the main device; it times the lanes itself, and other devices carry only buttons and start lights. See [Carrera Digital Control Unit](../operations/hardware/carrera-control-unit.md).

What you can do on the tab:

- **Add device**: choose the **Kind of the new device**, type a **Name of the new device** and click **Add device**.
- The settings button of a row shows that device's connection below the table: port, box number, network address or uid, as its kind asks.
- The button **Read pins** asks the device which inputs and outputs it has (see [Reading a device's pins](#reading-a-devices-pins)).
- The test button (**Test …**) opens **Test connector** with that device's settings, for administrators.
- **Pin use** below each device lists every pin the profile uses on it and what for. It flags outputs used twice, and marks an input with several uses as allowed but worth a check (see [One input for several things](#one-input-for-several-things)). A power relay that lanes share is not flagged: it is listed once with its lanes, e.g. "Lanes 1, 2: shared power relay".

The simulator has two settings of its own:

| Setting | When ticked |
|---|---|
| **Halt all cars at once, as a digital system** | It stops and releases every car at once instead of switching a relay per lane. |
| **Start lights of its own, as a digital system** | It times the start lights itself. |

### Reading a device's pins

Click **Read pins** in a device's row to have SlotPilot ask the device for its inputs and outputs. The pin fields then offer exactly those. The profile need not be saved for that, and its wiring may still be wrong, e.g. name a relay the device does not have.

- The button is there for the kinds of device that can be asked: the Cockpit-XP controllers and OSRP devices. The other kinds have no pins, or always the same ones.
- It cannot be clicked until the device's connection is filled in; point at it to see what is missing.
- A message says what the device has, e.g. "Due: 47 inputs, no outputs, firmware 1.5", or why it did not answer.
- SlotPilot neither configures the device nor sets its outputs.
- If the chosen track profile uses the device, SlotPilot disconnects it for this and connects it again afterwards.
- It works in setup only, not during a run, and not while a connector test or a firmware update is running.

> **Note:** A Cockpit-XP Arduino Due restarts when it is asked, so the answer takes a few seconds. What its outputs do meanwhile is up to the board: the track power may switch. Read its pins only while nobody is racing.

How to choose and connect each kind of device is in the Operations chapter:

- [Hardware](../operations/hardware.md): the kinds, choosing one, access rights, testing the wiring;
- [Cockpit-XP controllers](../operations/hardware/cockpit-xp.md), [OSRP devices](../operations/hardware/osrp.md), [Raspberry Pi GPIO](../operations/hardware/raspberry-pi-gpio.md), [Adalight start lights](../operations/hardware/adalight.md);
- [Several devices per track profile](../operations/hardware/several-devices.md): the main device, **On failure**, pins on several devices and clock matching.

## Lanes

A track has 1 to 16 lanes, the simulator at most 8. The **Lanes** tab has a row per lane:

- **Add lane** adds one after the last.
- The remove button of a row removes that lane.

| Setting | What it does | Default |
|---|---|---|
| **Name** | The lane's name in race control and the race views. | empty: "Lane 1", "Lane 2", … |
| **Colour** | The lane's colour everywhere in SlotPilot. | a colour no other lane has |
| **Minimum lap time (s)** | Passes sooner than this after the last one are thrown away as a bouncing sensor. | 1.5 s (a new lane takes the one before it) |
| **Lap length (cm)** | How long a lap on this lane is, in whole centimetres. The race views show the speed of the last and best lap from it, as the model's own or scaled up to the real car's (see [Race profiles](race-profiles.md#general) for the scale). | unknown |
| **Refuelling** | Where cars of this lane refuel, see [Refuel point](#refuel-point). | **Over the start/finish sensor** |
| **Timing points** | How many timing points the lane has, see [Timing points and speed trap](#timing-points-and-speed-trap). | none |
| **Top speed** | How the lane's top speed is measured. | **not measured** |

### Wiring

With a device that has pins (any but the simulator and an LED start light), the **Lanes** tab also has the table **Wiring**, with a row per lane:

- **Start/finish sensor**: the input that counts the laps. Every lane needs one unless the simulator is the main device.
- **Track power relay**: the output that switches the lane's power. Several lanes may share one, see [A relay for several lanes](#a-relay-for-several-lanes).

A lane's chaos button is on the **Buttons** tab, with the lane chosen there (see [Buttons](#buttons)).

How to fill in a pin:

1. Type the pin's number in the field, or pick it from the list of the device's pins. With several devices it names the device too, e.g. `Due · 4`.
2. Beside it, choose the level: **active when** **Low** or **High** for inputs, **on when** **Low** or **High** for outputs.

Refuel sensors, timing points and speed trap sensors have their pins in the table **More sensors** below, once a lane uses them.

See [Several devices per track profile](../operations/hardware/several-devices.md#wiring-across-devices) for pins on more than one device.

#### A relay for several lanes

Every output is used once, with one exception: lanes may share a track power relay. Give them the same output of the same device, with the same **on when** level; the editor reports different levels as a problem. That output can be nothing else, such as a start light's lamp.

A shared relay switches all its lanes at once:

- It stays on while any of its lanes should have power, and goes off only once none of them should. So a lane that finishes, is knocked out or is left unused by a bracket keeps its power while another lane on the relay still drives; the standings show **Power off** for it only once the relay is off (see [Track power](practice-qualifying-race.md#track-power)).
- Pause, chaos and the end of the run switch it off, as every relay.
- In the track test, switching it switches all its lanes, and each of them says which lanes it shares the relay with (see [Testing the wiring](../operations/hardware.md#testing-the-wiring)).

#### One input for several things

An input may be used for several things at once, of one lane or of several, buttons included. Pick the same input in each field. Typical uses:

- The start/finish sensor is also the exit (or the entry) of the lane's refuel zone. Every pass counts its lap; as the exit it also ends a stop under way, as the entry it begins one.
- The start/finish sensor is also a timing point.
- One chaos button for several lanes, e.g. between two drivers' stands: see [Chaos buttons and switches](#chaos-buttons-and-switches).

The editor shows a warning that names the input and its uses, in case it was a slip. The track profile can be saved all the same.

> **Note:** SlotPilot 0.3.0 and older cannot import a track profile with such an input.

### Refuel point

**Refuelling** says where cars of the lane refuel and change tires:

| Choice | Where the car stands |
|---|---|
| **Over the start/finish sensor** | On the start/finish sensor. |
| **Over a refuel sensor of its own** | On its **Refuel sensor**. |
| **In a refuel zone (entry and exit sensor)** | Between its **Refuel zone entry** and **Refuel zone exit**. Both must be on the same device. |
| **Not at all** | The lane has no refuel point. |

The light sensors of a Bepfe-Impulselektronik only report passes, so with them only a refuel zone works: see [Refuelling](../operations/hardware/bepfe.md#refuelling).

Tires and rain are off on a track without a refuel point. How fuel, pit stops and tires work in a race: [Fuel and pit stops](fuel-and-pit-stops.md).

### Timing points and speed trap

Timing points split a lap into sectors, for sector times in the results and the analysis.

- Add them per lane with **Add timing point**; **Remove last timing point** takes the last one off.
- A lane has up to 8, in the direction of travel: timing point 1 ends sector 1, and the last sector ends at start/finish.
- Lanes may have different numbers of points.

**Top speed** measures the fastest speed on a lane:

- **not measured**;
- **speed trap (two sensors)**: a **Speed trap entry** and **Speed trap exit** on the same device, and their **Distance (cm)**;
- **over a sector**: the **Sector** whose time gives the speed, and its **Sector length (cm)**. The lane needs timing points for this.

## Buttons

The **Buttons** tab lists every button and switch at the track in one table: chaos buttons of one lane, of several or of none, start buttons and ready buttons. Add as many as you like, on any device with inputs for them: the Cockpit-XP Arduino Due, the Cockpit-XP USB-Box, an OSRP device or the Raspberry Pi's own pins. Not on an LED start light, which has no inputs, nor on a Bepfe-Impulselektronik, whose inputs are light sensors only.

1. Click **Add button**. A new row "Button 1", "Button 2", … appears.
2. Set its pin and **active when**. An input may have other uses too: see [One input for several things](#one-input-for-several-things).
3. Choose what it **Does**: **Chaos**, **Start** or **Ready**.
4. For chaos, choose its **Kind** and its **Lane** (see below). A start button is always a button of no lane, so the editor offers neither. A ready button is always a button of a lane: choose its **Lane**.

**Remove** takes one out. Removing a lane on the **Lanes** tab removes its chaos and ready buttons too.

With a Carrera Digital Control Unit as the main device, the table begins with its **Control Unit start key**, whose action you choose and which cannot be removed: see [Carrera Digital Control Unit](../operations/hardware/carrera-control-unit.md#the-start-key).

**Pin use** on the **Devices** tab names each input by its row, e.g. "Button 3: chaos, lane 2", "Button 4: start" or "Button 5: ready, lane 1".

### Chaos buttons and switches

A chaos button pauses the run, as race control's **Pause** does.

- **Lane**: a lane's chaos button, e.g. at the driver's stand, names its lane when it is pressed. With **No lane** it is a chaos button for a marshal or race control. A lane may have more than one.
  - One button can belong to several lanes: add it once for each lane, with the same input, **active when** and **Kind**. A press is then one chaos that names the drivers of all these lanes.
- **Kind**:
  - **Button**: race control resumes after it.
  - **Switch**: the race goes on once every switch is off again; race control cannot start or resume while one is on.

A penalty for pressing a lane's own chaos button can be set in the race profile: see [Penalties and corrections](penalties-and-corrections.md). It applies to chaos buttons with a lane; a button of several lanes costs each of their drivers the penalty.

The page **Test track profile** shows each lane's chaos buttons, pressed or released.

### Start buttons

A start button starts the race from the track, e.g. one at race control's desk and one at the start line. Choose **Start** under **Does**, and set **Hold before it fires (s)** below the table for all start buttons of the track: from 0.5 to 5 s, 1 s unless you change it.

What a press does is in [Starting by a button at the track](practice-qualifying-race.md#starting-by-a-button-at-the-track). A short tap does nothing; a button held fires once and fires again only after it was released. On an OSRP device a start button is a plain input: unlike a chaos input, it never switches the device's outputs off.

The page **Test track profile** shows whether each start button is pressed.

### Ready buttons

A ready button at a driver's stand lets the driver say they are ready to start. Choose **Ready** under **Does** and the **Lane** it belongs to; a lane may have more than one. A press says ready, a second press takes it back. It never starts anything.

What it does before a race and before each heat is in [Ready to start](practice-qualifying-race.md#ready-to-start); a race profile can have the start buttons wait until everyone is ready (**Start only when all are ready**, see [General](race-profiles.md#general)). A short tap is enough; a button that bounces counts once. On an OSRP device a ready button is a plain input that never switches the device's outputs off.

The page **Test track profile** shows each lane's ready buttons, pressed or released.

A track profile without ready buttons stays as it was.

> **Note:** Track profiles of SlotPilot 0.1.0 kept a lane's chaos button in the lane and the others apart. They load as they are, with their buttons in the one list, and are saved in the new form the next time. Exported files of 0.1.0 import the same way.

## Start lights

On screen, the start lights work without any setup. The **Start lights** tab adds lamps at the devices that light up in step with them, up to 16 start lights over all devices.

1. Choose the **Device of the new start light**, where several devices can carry lamps.
2. Click **Add start light**.
3. Choose its **Type**:
   - **Five-light start lights**: **Red 1** to **Red 5**, **Green** and **Yellow**. With fewer than five reds, the last stays on until the start.
   - **Traffic light**: **Red**, **Yellow** and **Green**.
   - **Drag tree**: **Amber 1** to **Amber 3** (from the top), **Green** and **Red**. During a pause all three ambers light up.
4. Give its lamps an output each and choose **on when** **Low** or **High**. Leave a lamp empty if you don't have it.
5. Tick **Yellow flashes (otherwise steady)** if the yellow lamp should flash during a pause; for a drag tree it is **The ambers flash (otherwise steady)**.

Changing the type keeps the lamps the new type has too, e.g. red 1, green and yellow from five-light start lights to a traffic light, and empties the others.

When the start lights are used is set in the race profile. Each light shows the start modes of its type and stays dark in the others. The green of a start by race control or a Le Mans start, and every pause, show on all of them as far as their lamps are wired. Below each start mode, the race profile names which lights show it, in part or not at all (see [Lamps at the track](start-lights.md#lamps-at-the-track)).

To check the wiring, **Test track profile** lists every lamp with its output and whether it is on, a drag tree's ambers too; an LED start light has a button for each lamp of its type (see [Test track profile](../operations/hardware.md#test-track-profile)).

> **Note:** In the [profile file](#what-a-track-profile-is), the type is `"type"`: `"traffic_light"` or `"drag_tree"`, with a drag tree's ambers in `"ambers"`. Without a type a start light is a five-light start light, as all of them were before there were types.

> **Note:** The start light at a Bepfe-Impulselektronik's own connectors is chosen in the device's settings on the **Devices** tab, not here. See [Bepfe-Impulselektronik](../operations/hardware/bepfe.md#start-light).

> **Note:** An LED start light is added on the **Devices** tab as a device of its own; its LEDs are given to the lamps on this tab. See [Adalight start lights](../operations/hardware/adalight.md#lamps).

## Track logo

A track profile may have a logo. It is printed when there is no [logo for printouts](results-and-analysis.md#logo-for-printouts), and the race views show it in place of the theme's logo and the SlotPilot logo (see [The designs](race-views.md#the-designs)).

1. Open the profile and the **General** tab.
2. Under **Logo**, click **Choose logo** and choose an image file (JPEG, PNG, WebP, HEIC or SVG).
3. Click **Save**.

**Remove logo** takes it off again.

The logo is kept as an image file beside the profile. It is part of backups, and goes with the profile when you download it. Each display can hide its logo (see **Show logo** under [Display settings](race-views.md#display-settings)).

## Export and import

Track profiles move between installations, e.g. to share them with another club.

**Download** in a profile's row saves it as a JSON file, with its logo inside.

To import:

1. Click **Import files…** above the list and choose one or more such files.
2. A profile with the same file name or the same name as one already there is listed under **Already there**. Choose **Skip** or **Replace** for each, or **Skip all** or **Replace all**.
3. Click **Import**.

A replaced profile keeps its file name. Replacing it with a file without a logo removes its logo.

> **Note:** Track profiles of the first format, from before SlotPilot 0.1.0, with one controller instead of a list of devices, are not read ("format version 1 is not supported"). Create them anew.
