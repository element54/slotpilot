# Practice, qualifying and race

This page shows you how to set up a run on the **Race** page, start it, pause it and end it, and what SlotPilot does with start lights, chaos, track power and an interrupted run.

A run is one practice session, qualifying, race or mini race, from the start until it is over.

## The race page

Race control works on the **Race** page (**Public** → **Race**). Everyone can open it and watch the standings. Logged in as race control or administrator, you also see:

- **Setup**: while nothing runs, what runs, the profiles and the drivers on the lanes;
- **Command bar**: below the header, the state of the run, the race clock and the buttons;
- **Notices**: about the devices, chaos switches, sensors and guests waiting to be accepted;
- **Penalties** and **Lap corrections**: once a run has started (see [Penalties and corrections](penalties-and-corrections.md)).

The header also shows **Track power on** or **Track power off** when the track has power relays, and the state of each device.

![The Race page in setup, logged in as race control, with the kind of run, the track and race profiles, the drivers and cars on four lanes and the standings below.](../images/race-control/practice-qualifying-race-setup.png)

## Setting up a run

1. Open **Public** → **Race**.
2. Under **Kind**, choose **Practice**, **Qualifying**, **Race** or **Mini race**.
3. Choose the **Track profile** (see [Track profiles](track-profiles.md)).
4. Choose the **Race profile** (see [Race profiles](race-profiles.md)). A mini race has a few fields of its own instead (see [Mini races](#mini-races)).
5. For a qualifying or a race, choose the **Series** and **Round** the result should count for, or **No series** (see [Heats and series](heats-and-series.md)).
6. Under **Drivers and cars**, choose a driver and a car for each lane (see [Drivers, cars and teams](drivers-cars-teams.md)). A race in heats has a list of **Drivers in the race** instead (see [Heats and series](heats-and-series.md)).
7. Click **Start**.

If you changed a profile file by hand, click **Reload profiles** to read the profiles again.

SlotPilot keeps what you chose in setup, also over a restart of the service: the profiles, what runs, the drivers and cars, the start order and the series.

> **Note:** A lane without a driver is not waited for. Its car may still drive, but the race ends once every lane with a driver has finished. A qualifying likewise only qualifies the lanes with a driver. With no driver on any lane, every lane counts.

### Practice

Practice is free driving. The race profile's **Practice & qualifying** tab says how the standings are ranked (**Best lap** or **Most laps**) and whether practice has a time limit (**With time limit**, **Time limit (min)**). Without one, practice goes on until you end it.

Fuel, tires and rain work in practice as in a race. There are no penalties or lap corrections in practice. At the end, the best placed driver is announced.

### Qualifying

A qualifying decides the pole position and can set the start order of a race in heats. The race profile sets the **Length per participant** (laps or minutes) and the **Format**:

- **Everyone at once**: all drivers on their lanes at the same time.
- **One at a time**: one driver after the other on one lane, in the order of the lanes they are on in setup. Each driver brings their car to the qualifying lane in turn.

With one at a time, the **Race** page shows who drives now and who is next. When a driver's run is over, the state is **Between runs**: click **Next run** to start the next driver. **End run** ends the current driver's run early.

Every new best time is announced as provisional pole, and the end with the pole position. Qualifying has no fuel, tires or rain. Penalties are limited to laps deducted, which strike the best laps, and disqualification.

### Races

A race is a **Lap race** or a **Time race**, as the race profile's **Race type** says:

- **Lap race**: the goal is the number of laps.
- **Time race**: the goal is the first pass after the time has run out. The lap under way is always driven to the end. "Time is up" is announced.

The race profile's **Finish** setting says when the others finish:

- **Everyone completes their own distance**: each driver finishes on reaching the goal.
- **After the leader: finish at the next pass**: once the leader has finished, everyone else finishes at their next pass.

A race can also be a [knock-out race](#knock-out-races) or a [consistency race](#consistency-races), and it can run in heats or as a tournament bracket when there are more drivers than lanes (see [Heats and series](heats-and-series.md)).

### Mini races

A mini race is a quick race without a race profile. Choose **Mini race** under **Kind** and fill in its fields in place of the race profile:

| Field | What it does | Default |
|---|---|---|
| **Race type** | **Lap race** or **Time race**. | **Lap race** |
| **Laps** | The laps of a lap race. | 10 |
| **Duration (min)** | The minutes of a time race, in half minutes. | 5 |
| **With fuel** | Whether the cars use fuel. | off |
| **Consumption per lap (%)** | The fuel a lap uses, in percent of a full tank. Shown with **With fuel**. | 5 |
| **Start lights** | Start lights before the start and before resuming. | on |

Everything else is as in a new race profile: everyone completes their own distance, the lap under way continues through a pause and the clock of a time race runs on. A mini race has no tires, rain, driving style, pit stop limits or driver change plan. The race profile you chose before stays chosen for the next race.

Its result is saved as a mini race. A mini race never counts for a series or a race evening.

## Race control's buttons

The buttons in the command bar change with the state of the run:

| Button | When | What it does |
|---|---|---|
| **Start** | In setup | Starts the run, after the start lights if they are on. |
| **Call off start** | While the start lights count down | Stops the countdown. Nothing has started. |
| **Pause** | While the run runs | Pauses the run. The track power goes off. |
| **Resume** | While the run is paused | Resumes the run, after the start lights if the race profile says so. |
| **Next run**, **Next heat** | Between the runs of a qualifying one at a time, or between heats | Starts the next driver's run or the next heat. |
| **End run**, **End heat** | During a qualifying or a heat | Ends the current qualifying run or heat early, with a result. |
| **Discard heat** | During a heat | Drops the heat without a result. It is driven again next. |
| **End with result** | While the run runs, is paused or between runs | Ends the whole run now. Drivers not at the finish are placed by the laps they have. |
| **Restart** | Once the run has started | Throws the run away and goes back to setup with the same choices. The run begins again when you click **Start** and is announced as a restart. A run that was already over keeps its result. |
| **Discard** | Once the run has started | Throws the run away without a result. A result saved already is deleted. |
| **Set up next** | Once the run is over | Goes back to setup for the next run. |

**End with result**, **Discard**, **Discard heat** and **Restart** ask first, since they cannot be undone.

![The command bar while a race runs, with the buttons Pause, End with result, Restart and Discard.](../images/race-control/practice-qualifying-race-commands.png)

While a race or practice with rain runs or is paused, the bar also has a **Rain** or **Dry** button (see [Fuel and pit stops](fuel-and-pit-stops.md)).

### Keyboard shortcuts

On the **Race** page (in the race views too while you are logged in as race control, except **?**):

- **Enter**: start, next run or next heat;
- **Space**: pause and resume;
- **Esc**: pause; it also calls off the start lights' countdown;
- **?**: the list of shortcuts.

Ending, discarding and restarting have no shortcut on purpose. With the simulator, the list also shows the keys that stand in for the track's sensors (see [Your first race with the simulator](../getting-started/first-race.md)).

### Running the race from a race view

Logged in as race control, you can also run the race from a race view, e.g. from the big screen: see [Running the race from a display](race-views.md#running-the-race-from-a-display).

## Start lights and false starts

Start lights count down as in Formula 1: five red lights come on one per second and go out after a random wait of 0.2 to 3 seconds. Lights out is the start. Then they show green for a moment. During a pause they show yellow.

The race profile's **Start lights** tab says when they count down: **Before every race and every heat**, **Before every qualifying run** and **Before resuming after a pause or chaos**. They show on the **Race** page, in every race view with tones, and on lamps at the track if the track profile wires them.

A car that passes start/finish while the lights are red makes a false start. The race profile says what happens:

- **Call off the start**: the countdown stops and "False start: … Start called off" is announced. Click **Start** again.
- **Only announce it, the start goes ahead**.

The race profile can also give an automatic penalty for a false start (see [Penalties and corrections](penalties-and-corrections.md)).

With **Track power on while the lights count down** (on by default), a driver who leaves too early makes a false start. Switched off, the power comes only with the start. For 2 seconds after a pause began (**Grace time after a pause (s)**), a pass while the lights count down to resume is no false start, since the cars still roll out.

> **Note:** A controller with start lights of its own, such as a digital system, times the countdown itself and judges false starts itself.

## Pauses and chaos

A pause stops the race. The track power goes off and the start lights show yellow. A run pauses when:

- you click **Pause**, or press **Space** or **Esc**;
- someone calls chaos;
- a device the run cannot go on without loses its connection.

What happens to the lap under way during a pause, and to the clock of a time race, is set in the race profile's **Race** tab under **On pause**: the **Running lap** **continues** or **starts again**, and the **Clock in a time race** **runs on** or **stops**.

### Chaos

Chaos is a pause that anyone may call, for example after a crash on the track:

- with a chaos button at the track: one per lane, or buttons without a lane, e.g. for a marshal;
- from a phone with the chaos button view, without a login.

Chaos is announced with the lane's driver, if the button belongs to a lane. Only race control resumes: click **Resume**.

A chaos input in the track profile can also be a switch. While any chaos switch is on, the race stays paused and race control cannot start or resume: the **Race** page says "Chaos switch on: … The race goes on once it is off." Once the last switch is off again, a pause that a switch made ends by itself, with the start lights if the race profile uses them before resuming.

The race profile can give an automatic penalty for pressing the lane's own chaos button (see [Penalties and corrections](penalties-and-corrections.md)).

### When a device is lost

The track profile says for each device what its loss does: **Pause the run** or **Only warn**. When the main device or a device set to pause loses its connection, the run pauses and "Connection to the controller lost" is announced. A device set to only warn is just logged, and the **Race** page says which devices the run goes on without.

A run starts or resumes only while the main device and every device set to pause are connected. Until then the **Race** page says "A run cannot start until these devices are connected: …" and **Start** and **Resume** are held back. See [Hardware](../operations/hardware.md).

## Track power

If the track has power relays, SlotPilot switches the lanes' power with the run:

| State | Track power |
|---|---|
| Setup and between runs | On, so cars can drive to the grid |
| Start lights counting down | On, unless the race profile switches **Track power on while the lights count down** off |
| Run running | On |
| Paused | Off |
| Run over | Off |
| Interrupted run offered for recovery | Off |

Single lanes can also lose their power while the others drive, where each lane has a relay of its own:

- **At the finish**: with **Switch a lane off once its driver has finished** in the race profile, a lane goes off that many seconds (**Delay (s)**, 2 by default) after its driver's finishing pass. This works in races, heats, a qualifying with everyone at once and practice with a time limit;
- **In a knock-out race**: when its driver goes out;
- **In a tournament bracket**: the lane left unused;
- **At a driver change**: if the race profile keeps the lane briefly without power (see [Driver changes in a run](drivers-cars-teams.md#driver-changes-in-a-run)).

The standings mark such a lane with **Power off**.

## Knock-out races

In a knock-out race, the driver with the fewest laps goes out at the end of each section, until one is left. Choose **Knock-out race** as the **Race type** in the race profile and set **One knock-out**: **every x laps of the leader** (5 by default) or **every x minutes** (2 by default, pauses not counted).

- **Who goes out**: whoever is last by laps. Laps taken off count. On equal laps, whoever completed their last lap later goes out.
- **Warning**: the driver in danger is warned 1 lap or 30 seconds before the end of the section ("Danger: …"), and every race view marks them. Set 0 for no warning.
- **Out**: "Knocked out: …" is announced. Their passes no longer count, and their lane loses its power at once where it has a relay of its own; elsewhere the driver stops by themselves.
- **The end**: the last driver left wins. The others are placed in the reverse order of going out; a disqualified driver comes last. The result shows the lap and time each driver went out.

Fuel, pit stops, penalties and teams work as in any race.

The **Race** page shows the section and how long until the next knock-out. A knock-out due during a pause comes when you resume. A race in heats can have a knock-out final (see [Heats and series](heats-and-series.md)).

## Consistency races

In a consistency race the most even laps win, not the most laps. Choose **Consistency race: the most even laps win** under **Ranking** in the race profile.

- Drivers are placed by the smallest spread (the standard deviation) of their lap times, leaving out the first lap.
- A driver is rated from 5 laps. Drivers with fewer laps come after all rated ones, by laps. On a tie, more laps win.
- Time penalties add to the spread. Laps deducted and disqualification work as usual.
- The **Race** page and the race views show each driver's spread, and how far the last lap was off the driver's own mean, in place of the gap.

It works for races in heats too, over all heats.

## Sensor bounce

If a lane's start/finish sensor keeps throwing passes away as too soon, the **Race** page says "Lane … sensor bounces: raise the minimum lap time or check the sensor." How many passes that takes is set in the track profile (**Bouncing sensors** under [General](track-profiles.md#general)). The race views show nothing of it. The race profile can turn the notice off.

## After a crash

SlotPilot keeps every run in its database as it goes. If the service stops during a run, for example after a crash or a power cut, the run is not lost.

When the service is back, the **Race** page shows **Interrupted race found**, with the kind, the profiles, when the run began and the race time it stopped at. The track power stays off meanwhile.

- Click **Continue (paused)** to go on where the run stopped. It comes back paused; click **Resume** when the cars are ready.
- Click **Discard** to throw the run away. SlotPilot asks first; heats of it already saved are deleted.

Results of runs and heats that ended before the crash are saved in any case. While a run waits to be recovered, the race views link to the **Race** page instead of offering **Start**, since a new start would throw that run away.
