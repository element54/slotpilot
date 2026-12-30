# Practice, qualifying and race

This page shows you how to set up a run on the **Race** page, start it, pause it and end it, and what SlotPilot does with start lights, chaos, track power and an interrupted run.

A run is one practice session, qualifying, race or mini race, from the start until it is over.

- [The race page](#the-race-page) and [Setting up a run](#setting-up-a-run): choose what runs and who drives.
- The kinds of run: [Practice](#practice), [Qualifying](#qualifying), [Races](#races) and [Mini races](#mini-races).
- [Race control's buttons](#race-controls-buttons), [Keyboard shortcuts](#keyboard-shortcuts), [Starting by a button at the track](#starting-by-a-button-at-the-track) and [Ready to start](#ready-to-start).
- [Pauses and chaos](#pauses-and-chaos), [Track power](#track-power), [Sensor bounce](#sensor-bounce) and [After a crash](#after-a-crash).

The start lights and the race formats have pages of their own: see [Start lights and false starts](start-lights.md) and [Race formats](race-formats.md).

## The race page

Race control works on the **Race** page (**Public** → **Race**). Everyone can open it and watch the standings. Logged in as race control or administrator, you also see:

- **Setup**: while nothing runs, what runs on the left and the drivers on the lanes on the right (see [Setting up a run](#setting-up-a-run));
- **Command bar**: below the header, the state of the run, the race clock and the buttons, and from the start on a line with the newest race events, e.g. a pit stop or a new leader. Swipe or scroll the line sideways for those that do not fit;
- **Notices**: about the devices, chaos switches, sensors and guests waiting to be accepted;
- **Penalties and corrections**: once a run has started, the buttons at each driver's row of the standings to give one, and beside the standings the list of those given (see [Penalties and corrections](penalties-and-corrections.md)).

In a narrow window or on a phone, everything stands in one column, one below the other.

The header also shows **Track power on** or **Track power off** when the track has power relays, and the state of each device.

![The Race page in setup, logged in as race control, with the kind of run, the track and race profiles, the laps and the name of the race on the left, the box Race days below them, and the drivers and cars on four lanes on the right.](../images/race-control/practice-qualifying-race-setup.png)

## Setting up a run

1. Open **Public** → **Race**.
2. Under **Kind**, choose **Practice**, **Qualifying**, **Race** or **Mini race**.
3. Choose the **Track profile** (see [Track profiles](track-profiles.md)).
4. Choose the **Race profile** (see [Race profiles](race-profiles.md)). A mini race has a few fields of its own instead (see [Mini races](#mini-races)). Below it, change how long the run lasts if you like (see [Changing the length](#changing-the-length)).
5. Optionally, give the run a name under **Name of the race**, e.g. "Club race December" (at most 60 characters).
6. Under **Drivers and cars**, choose a driver and a car for each lane, or [type the name](drivers-cars-teams.md#typing-a-name) of a guest (see [Drivers, cars and teams](drivers-cars-teams.md)). More drivers than lanes: see [Choosing the drivers](#choosing-the-drivers).
7. Click **Start**.

To count a single race for a race series, assign its result once it is saved (see [Assigning a result to a series](results-and-analysis.md#assigning-a-result-to-a-series)).

If you changed a profile file by hand, click **Reload profiles**, the button beside the race profile, to read the profiles again.

SlotPilot keeps what you chose in setup, also over a restart of the service: the profiles, the length set there, what runs, the drivers and cars, the start order and the name of the race.

> **Note:** A lane without a driver is not waited for. Its car may still drive, but the race ends once every lane with a driver has finished. It comes after the lanes with a driver, whatever its laps, so it never leads, wins or, with **After the leader: finish at the next pass**, ends the race of the others. A qualifying likewise only qualifies the lanes with a driver. With no driver on any lane, every lane counts.

### Choosing the drivers

**Drivers and cars** is one list for every kind of run. It stays when you choose another kind, race profile or track, so you choose your drivers once for the practice, the qualifying and the race. The number beside the heading says how many they are.

- **On a lane**: choose a driver or a team in the lane's **Driver** box. Anyone new comes in for the driver there. Somebody who is in the list already changes places with them, and both keep their cars.
- **Below the list**: choose a driver or a team under **Add a driver or team …**; they get the first free lane. You can go on typing the next name at once. **Whole club** adds every driver who is still missing, without guests, and the bin takes everyone off the list.

With more drivers than lanes, those left over stand under **Without a lane** and wait. To let one of them drive, choose them on a lane, where they come first in the list. If a lane is free, the arrow at their row puts them on it. **Remove** takes somebody off the list. When a driver with a lane leaves the list, the first who waits moves up.

In a race view, race control opens the list with [**Drivers**](race-views.md#changing-the-drivers).

What starts with drivers without a lane:

| Kind | What happens |
|---|---|
| Race in heats | Everyone in the list drives, see [Races in heats](heats.md). |
| Qualifying | Everyone in the list drives, by turns, see [Qualifying](#qualifying). |
| Race without heats, mini race | Nothing starts, so that nobody is left out by mistake. A notice names who has no lane. For a race, choose a race profile with heats, or take drivers off the list. |
| Practice | Those on the lanes drive, the others wait for a lane, see [Taking turns in practice](#taking-turns-in-practice). |

### Changing the length

Below the **Race profile**, setup shows how long the run lasts, as the race profile says: **Laps** or **Duration (min)** for a race and a qualifying, **Time limit (min)** for practice. Change it for the next runs, e.g. a shorter race when time is short, without a race profile of its own for each length. The race profile itself stays as it is.

- A race in heats takes it for each heat, as the race profile's length is. A consistency race takes it as any race.
- It stays a lap race or a time race, as the profile is: you change the number, not the kind. Practice without a time limit has no field, and a knock-out race of one run has none either: it lasts until one driver is left. A [mini race](#mini-races) has its own fields.
- While it differs from the race profile, setup says **Differs from the profile** with the profile's length; **As in the profile** sets it back.
- A length SlotPilot refuses, e.g. after another browser has started the run, goes back to the one in effect, and a notice says why.
- It holds until you choose another race profile, also over a restart of the service. Each kind keeps its own: a changed race length stays when you switch to practice and back.
- Once a run has started it stays as it began, also between the heats of a race in heats and after a crash of the service. If you continue a run after a crash with another race profile than the one chosen in setup, that run's profile is chosen afterwards, with its own length.

The race views count to the changed length, e.g. "3 / 15" laps or the time left of 15 minutes, and the result and its printout show the length driven. Records, race series and race days count the run as any other.

### Naming a run

The **Name of the race** names the next run once it begins, after the start lights. All results of the run share it, e.g. the heats and the overall result of a race in heats. Wherever a result shows, the name comes before the kind of run, e.g. "Club race December · Heat 3": in the results and their printouts, certificates and exports, the analysis, the event log, the replay, the slide show, race series, race days, records and the race control log. Without a name, a result is titled by the kind of run.

- While the run is under way, the command bar shows its name beside the race clock, also after you renamed it on its result. A name changed in another browser shows there once the run is paused, resumed or ends.
- Starting the next heat, group or driver does not change the name: the run goes on.
- The name belongs to the setup and is kept by SlotPilot, also over a restart of the service: every browser of race control shows the same name, and a change shows on the others once you leave the field, press **Enter** or stop typing for a moment.
- It stays after **Start**, so once you restart or discard the run, the next **Start** names it again. **Set up next** empties it for the next run.
- The field is on the **Race** page only, but a start from the buttons over a race view names the run with it too.
- Name or rename a run later on its result (see [A result](results-and-analysis.md#a-result)).

### Practice

In practice everyone just drives, without a goal to reach. The race profile's **Practice & qualifying** tab says:

- how the standings are ranked: **Best lap** or **Most laps**;
- whether practice has a time limit (**With time limit**, **Time limit (min)**). Without one, practice goes on until you end it.

Fuel, tires and rain work in practice as in a race. There are no penalties or lap corrections in practice.

At the end, the best placed driver is announced.

#### Taking turns in practice

With more drivers than lanes, let them take turns in one practice: put a driver on a lane while the others wait, and relieve them whenever you like. While a practice runs or is paused, also after chaos, the **Race** page shows race control the list **Drivers and cars** below the standings, as in setup. In a race view, [**Drivers**](race-views.md#changing-the-drivers) opens it.

- **Put somebody on a lane**: under **Without a lane**, click the arrow with the number of the lane at their row. If somebody drives there, they make way and wait; free lanes stand out in colour. Or choose them in the lane's **Driver** box.
- **Swap two lanes**: choose the driver of one lane in the **Driver** box of the other. Both keep their cars.
- **Take somebody off a lane**: click the arrow down at the lane. They wait, and the lane stays free until you put somebody on it.
- **Add drivers** below the list, also a guest by their name. They wait until you put them on a lane.
- **Take somebody off the list** with **Remove** at their row. What they have driven stays in the result.
- **Change the car** beside the driver, on a lane or while they wait.

![The Race page during a practice of six drivers on four lanes: the standings of the lanes, below them the list with the driver of each lane and two drivers without a lane, and beside them the overall standings.](../images/race-control/practice-turns.png)

What happens at a change:

- The lap under way counts for nobody. The new driver's first lap begins with their first pass at start/finish.
- The car starts with a full tank and new tires, as at the start of the practice. The same holds after a new car, and for a driver who comes back.
- Who comes back goes on where they left off: their laps and best lap are kept.

Once a driver has changed, **Overall standings** beside the standings of the lanes show everyone who has driven, with the lane of their best lap; **driving** marks those on a lane now. Places and the fastest lap go by everyone, also on the race views. Views with one list, such as **Timing tower**, show the drivers without a lane too, unless the display shows only some lanes.

The practice has one result with everyone who had a lane. It lists each driver's laps by their stints on the lanes, and records and statistics count for the driver, the lane and the car of the lap. The event log says who came onto which lane, e.g. "Mia on lane 2 from now on".

- Once the time limit is reached or the practice is over, drivers cannot be changed any more.
- A [team](drivers-cars-teams.md) takes turns as one entry. Its own drivers change as in any run (see [Driver changes in a run](drivers-cars-teams.md#driver-changes-in-a-run)).
- Laps on a lane without a driver count for nobody. The result keeps them for the lane.
- At the end the best driver is announced, also if they have no lane any more.

### Qualifying

A qualifying decides the pole position and can set the start order of a race in heats. The race profile sets the **Length per participant** (laps or minutes) and the **Format**:

- **In groups, everyone once**: if every driver has a lane, all drive at once, each on their own lane. With more drivers than lanes they drive in groups one after the other, as even as they go: 9 drivers on 4 lanes are three groups of 3.
- **In groups, everyone on every lane**: everyone drives once on each lane, in changing groups. With more drivers than lanes, some sit out in each group. A driver's best lap counts, whatever lane it was on.
- **One at a time on the same lane**: one driver after the other, everyone in the list, on the lane chosen in the race profile. Each driver brings their car to the qualifying lane in turn.

SlotPilot draws who drives in which group and on which lane. If everyone has a lane and drives only once, nothing is drawn: they keep the lanes they were put on, and one at a time they go in the order of their lanes.

#### The groups

Below the drivers, setup shows what was drawn: **Groups** with the drivers of each group on their lanes, or one at a time **Order** with the drivers one after the other. The drivers above then have no lane to choose. To change the draw:

- **Draw again** draws everyone anew, also [from a race view](race-views.md#drawing-again-and-noting-positions).
- To swap two drivers, on the **Race** page only, click one of them in the plan, then the other. They trade places in every group they drive in. **Esc**, or a second click on the first, calls it off. With the keyboard, go to a driver with the Tab key and press **Enter** or the space bar.

Once the qualifying has started, the groups stay as they are.

![The Race page in setup of a qualifying with six drivers on four lanes: the list of drivers and below it the two groups drawn, each driver on their lane, with the button Draw again.](../images/race-control/qualifying-groups-setup.png)

#### Running the groups

1. Click **Start** for the first group or driver.
2. When they are done, the state is **Between groups**, or one at a time **Between runs**. A group's end is announced with its number and who leads the qualifying so far.
3. Click the button that starts the next group or driver, e.g. **Start group 2** or **Start Mia's run**.

The **Race** page shows who drives now or next, the standings of the group on the track, the groups with **running**, **next** or **driven**, and beside them the **Overall standings** by best lap.

![The Race page between two groups: the button Start group 2, the groups with the first driven and the second next, and the overall standings by best lap.](../images/race-control/qualifying-groups-between.png)

- **End group 2** or **End Mia's run** ends the group or driver under way early; the laps driven count.
- **Discard group 2** or **Discard Mia's run** drops what they have driven since their start. The same drivers drive it again next. One at a time, it is there only with more drivers than lanes.
- **End whole qualifying** ends the qualifying with the laps driven so far.

Race views name the group or driver in their title. The fastest lap they show and highlight is that of everyone so far, also if its driver is not on the track any more. The places are those within the group; one at a time, the driver's place among all so far. Between the groups the views show a finish screen like that [of a heat](heats.md#the-finish-screen-of-a-heat): the group just driven, the next one and the overall standings; one at a time the standings of all so far and who is next.

Penalties and lap corrections go to the group on show, those on the saved result to the group you choose (see [Penalties in races in heats](penalties-and-corrections.md#penalties-in-races-in-heats)).

The qualifying has one result: everyone by their best lap over all groups. It gives the pole position and the start order.

Every new best time is announced as provisional pole, and the end with the pole position.

Qualifying has no fuel, tires or rain. Penalties are limited to laps deducted, which strike the best laps, and disqualification.

### Races

A race is a **Lap race** or a **Time race**, as the race profile's **Race type** says:

- **Lap race**: the goal is the number of laps.
- **Time race**: "Time is up" is announced when the time has run out. What happens then, the race profile's **At time end** says:
  - **Finish the lap under way**: the goal is the first pass after the time has run out, so the lap under way is driven to the end;
  - **Power off, enter the metre lap**: the race ends at once, see [The metre lap](#the-metre-lap).

The race profile's **Finish** setting says when the others finish (not with the metre lap):

- **Everyone completes their own distance**: each driver finishes on reaching the goal.
- **After the leader: finish at the next pass**: once the leader has finished, everyone else finishes at their next pass.

With a [pursuit start](race-formats.md#pursuit-start), the setup shows at each lane the **Start gap** it would get from the qualifying, and once the race runs, the standings count down under each lane's name until its own green, e.g. "Start in 3.2" (see [Racing it](race-formats.md#racing-it)).

#### The metre lap

With **At time end** set to **Power off, enter the metre lap**, a time race stops the moment its time is up:

1. The track power goes off on every lane, and once the cars have rolled out, passes no longer count. Without relays, the drivers stop at the "Time is up" announcement.
2. The race views show **Entering metre laps** with the standings so far. Pause, chaos and the start buttons do nothing now.
3. On the **Race** page, the **Metre lap** box beside the standings (in a race view logged in as race control, [a dialog that opens by itself](race-views.md#entering-the-metre-lap-in-a-race-view)) has a field for every lane with a driver. Enter in each how far the car got on its last lap, in marks along the track: a whole number from 0. An empty field counts 0. If the track profile says how many [marks per lap](track-profiles.md#general) the track has, a number too large for it is refused, else there is no upper limit.
4. Click **Confirm**, or press Enter in the last field (in the others, Enter goes on to the next). Only now is the race over, and the winner announced. The values cannot be changed afterwards.

![The Metre lap box on the Race page once the time is up: a field per lane with its driver, three of them filled in with marks and the fourth empty, and the Confirm button.](../images/race-control/metre-lap.png)

On the same laps, more marks win; on the same marks too, whoever completed the last lap first. The standings, the finish screen, the saved result, its printout and CSV (column `metre_lap`) and the certificates show the metre lap with the laps. On screen and in print it stands behind them, "123,47" (with a comma in every language), which means 123 laps and 47 marks. It is not a decimal number: "123,47" is ahead of "123,5". If the track profile says how many [marks per lap](track-profiles.md#general) the track has, the marks are filled up with zeros, "123,047" and "123,005", so that they compare at a glance. In a CSV, laps and marks stay in columns of their own. On the podium every driver's laps and metre lap follow the gap, e.g. "+2 laps · 121,12".

- Without power the cars still roll a little. A car that crosses the line within 3 seconds after the end gets that lap too, and its metre lap then begins at the line. The lap counts for the distance only: its time is never a best lap and counts for no average or record (lists of laps mark it with "*"), and it uses no fuel and no tires. Confirm the metre laps once every car stands still.
- A car that crossed the line just before the end still gets its lap when the device reports the pass a moment later, for example after a short break of its connection, as long as you have not confirmed the metre laps or ended the race.
- **End race** while the metre laps are entered ends the race without them. It asks first and says what is lost: the metre laps do not count and cannot be added afterwards. Confirm with **End race without metre laps**. In a race in heats it asks for the missing metre laps instead (see [Ending the race early](heats.md#ending-the-race-early)). **Discard race** and **Restart race** work as ever.
- **End race** before the time is up asks for the metre laps, too, so that everyone is ranked alike. Press **Pause** first, so that the cars stand. Then enter how far each car got on its last lap and click **End race** in the dialog; an empty field counts 0, and the metre laps cannot be changed afterwards. **Cancel** or Esc goes back to the race.
- In a [race in heats](heats.md) the metre lap counts only after a driver's last heat, see [The metre lap in heats](heats.md#the-metre-lap-in-heats).
- If the service stops while the metre laps are entered, continuing the race after the restart brings you back to the entry. Metre laps confirmed before are kept.

The metre lap is off in a new race profile, which finishes the lap under way; race profiles you already have stay as they are. A knock-out race always finishes the lap, and practice, qualifying and mini races have no metre lap.

A race can also be a [knock-out race](race-formats.md#knock-out-races) or a [consistency race](race-formats.md#consistency-races), and it can run in heats or as a tournament bracket when there are more drivers than lanes (see [Races in heats](heats.md) and [Tournament brackets](brackets.md)).

### Mini races

A mini race is a quick race without a race profile. Choose **Mini race** under **Kind** and fill in its fields in place of the race profile:

| Field | What it does | Default |
|---|---|---|
| **Race type** | **Lap race** or **Time race**. | **Lap race** |
| **Laps** | The laps of a lap race. | 10 |
| **Duration (min)** | The minutes of a time race, in half minutes. | 5 |
| **With fuel** | Whether the cars use fuel. | off |
| **Consumption per lap (%)** | The fuel a lap uses, in percent of a full tank. Shown with **With fuel**. | 5 |
| **Start lights** | Five-light start lights before the start and before resuming. | on |

Everything else is as in a new race profile:

- everyone completes their own distance;
- the lap under way continues through a pause;
- the clock of a time race runs on.

A mini race has no tires, rain, driving style, pit stop limits or driver change plan.

Its result is saved as a mini race. A mini race never counts for a series or a race day.

> **Note:** The race profile you chose before stays chosen for the next race.

## Race control's buttons

The buttons in the command bar change with the state of the run, and each says what it acts on:

- **One heat, group or driver** of the run, by its number or name: **End heat 2**, **Discard group 3**, **Start Mia's run**, **Start final**.
- **All of it**: **End race**, **End qualifying**, **End practice** or **End mini race**. Where it has heats, groups or drivers one at a time, the button says so: **End whole race**, **End whole qualifying**. These stand apart from those for the part under way.

| Button | When | What it does |
|---|---|---|
| **Start** | In setup | Starts the run, after the start lights if they are on. |
| **Call off start** | While the start lights count down | Stops the countdown. Nothing has started. |
| **Pause** | While the run runs | Pauses the run. The track power goes off. |
| **Resume** | While the run is paused | Resumes the run, after the start lights if the race profile says so. |
| **Start heat 2**, **Start group 2**, **Start Mia's run** | Between heats, or between the groups or drivers of a qualifying | Starts the next heat, group or driver. |
| **End heat 2**, **End group 2**, **End Mia's run** | During a heat, or a qualifying of several groups or drivers | Ends only the heat, group or driver under way early; what was driven counts. In a race ending with the metre lap, a heat asks for the [metre laps](heats.md#ending-a-heat-early) first if it is the last one of a driver. |
| **Discard heat 2**, **Discard group 2**, **Discard Mia's run** | During a heat, or a qualifying of several groups or drivers | Drops only the heat, group or driver under way, without a result. It is driven again next. |
| **End race**, **End whole race** | While the run runs, is paused or between runs | Ends all of it now, as the button says **with result**. Drivers not at the finish are placed by the laps they have. |
| **Restart race**, **Restart whole race** | Once the run has started | Throws all of it away and goes back to setup with the same choices. The run begins again when you click **Start** and is announced as a restart. A run that was already over keeps its result. |
| **Discard race**, **Discard whole race** | Once the run has started | Throws all of it away without a result. A result saved already is deleted. With a qualifying already over, its start order and best laps go too: until the next one there is no order **by qualifying** and no start gap. |
| **Set up next** | Once the run is over | Goes back to setup for the next run. During a [race day](series-and-race-days.md#during-the-race-day) the button names the next step instead, e.g. **Next: Qualifying**. |

Ending all of it, discarding and restarting ask first, since they cannot be undone.

![The command bar while a race runs: the race clock with the name of the race beside it, the buttons Pause, End race, Restart race and Discard race, and below them the line with the newest race events.](../images/race-control/practice-qualifying-race-commands.png)

While a race or practice with rain runs or is paused, the bar also has a **Rain** or **Dry** button (see [Fuel and pit stops](fuel-and-pit-stops.md)).

### Show a race view after the start

Beside **Start** (between heats, groups or drivers beside the start of the next one), **Show after the start** chooses what this browser shows once the start is given:

- **Stay here**: the **Race** page stays (the default).
- one of your [saved presets](race-views.md#presets), with its lanes, look and sound, also one not marked **Show in menu**. Without any preset, a link leads to **Set up a display**, where you [save one](race-views.md#saving-a-preset).

The view opens in the same tab, right after the click or **Enter**, so you see the start lights there. The browser's back button brings you back to the **Race** page.

- The choice is kept in this browser. Other browsers have their own, and only the one that gave the start changes its page.
- If the start is refused, or you answer a question before it with no, the **Race** page stays.
- A start by a start button at the track or from a race view changes no page. **Restart race** goes back to setup and stays there; the **Start** after it counts.
- If the preset is deleted, the field shows **Stay here** again. A renamed preset stays chosen.

> **Note:** A view with sound asks for a click first, and until then only a pause works as a key (see [Sound on a display](race-views.md#sound-on-a-display)).

### Keyboard shortcuts

On the **Race** page (in the race views too while you are logged in as race control, except **?**):

- **Enter**: start, also the next heat, group or driver (asking first while not everyone is ready, see [Ready to start](#ready-to-start));
- **Space**: pause and resume;
- **Esc**: pause; it also calls off the start lights' countdown. In the form for a penalty or a correction it closes the form instead, and the run goes on;
- **?**: the list of shortcuts.

While a dialog is open, e.g. a question or the list of drivers:

- **Space** still pauses the run or calls the countdown off, unless you are typing text in a field. The dialog stays open and the question unanswered, and a second press does not resume.
- **Enter** presses the button in focus. In a question that asks before something is lost, that is **Cancel** at first.
- **Esc** closes the dialog and does not pause.

After you leave a result, enter metre laps, or end, discard or restart something, **Start** and **Enter** wait 1.5 seconds, so that one press too many starts nothing. In a race view they also wait after you note positions.

With the simulator, the list also shows the keys that stand in for the track's sensors (see [Your first race with the simulator](../getting-started/first-race.md)).

> **Note:** Ending, discarding and restarting have no shortcut on purpose.

### Running the race from a race view

Logged in as race control, you can also run the race, or a whole race day, from a race view on a single monitor: see [Running the race from a display](race-views.md#running-the-race-from-a-display).

### Starting by a button at the track

Start buttons wired to the track's devices (see [Start buttons](track-profiles.md#start-buttons)) start the race from the track, e.g. from race control's desk or the start line. Hold one until it fires: 1 s unless the track profile sets another time. A short tap does nothing, and a button fires once per press.

| When | What a press does |
|---|---|
| In setup | Starts the run as you set it up, as **Start** does: with the start lights of the race profile and the name of the next run. |
| Between heats, or between the runs of a qualifying | Starts the next heat, group or driver, as the button does, e.g. **Start heat 2**. |
| While the run is paused | Resumes, as **Resume** does. |
| While the run runs, or the start lights count down | Nothing. |
| Once the run is over | Nothing: a button never restarts. Click **Set up next** or **Restart race**. |

A button needs no login: whoever can reach it may start, as with a chaos button. It is held back by what holds back **Start** and **Resume**: a device that is missing or still matching its clock, a firmware update, a race in heats without drivers, a chaos switch that is on, and a run waiting to be continued after a crash (see [After a crash](#after-a-crash)); with **Start only when all are ready** in the race profile also a driver not ready yet (see [Ready to start](#ready-to-start)).

When a press can start nothing, the race views sound a warning and say why (the event **Start button: nothing starts** in the group **Technical**, chosen per display as the other events, see [Sound on a display](race-views.md#sound-on-a-display); a link or preset that chose its events itself plays it once it is ticked there), race control sees the reason as a notice, and the log of commands keeps "Start by button refused" with the reason and the button. A start or resume by a button is logged as such, with the button's device and input; it names no user.

### Ready to start

With ready buttons at the drivers' stands (see [Ready buttons](track-profiles.md#ready-buttons)), the drivers say when they are ready: before a race starts from setup, and before each heat of a race in heats. Practice, qualifying and mini races ask nobody, and neither does a resume after a pause or chaos.

- Each lane with a driver and a ready button is asked. A race without any driver asks every lane with a ready button.
- The **Race** page shows **Ready** or **Not ready** at each lane asked, and how many are ready, e.g. **Ready to start: 2 of 3**. In a race in heats it shows them in the heat plan, at the drivers of the next heat. Click the mark to set a lane ready or not ready by hand, e.g. for a driver without a button; the log of commands keeps that.
- Before a race the race views show **Ready** or **Not ready** on each lane until the start (see [Race views](race-views.md#ready-to-start)); between heats only the **Race** page shows it. The views announce "Everyone is ready" when the last one is (the event **Everyone ready to start** in the group **Start & course**).
- A lane is not ready any more after a start, and when it gets another driver or car, even if it gets the first one back afterwards. A countdown of the start lights called off with a pause keeps who was ready. After a crash of the service everyone presses again.

Nothing starts by itself when everyone is ready. With **Start only when all are ready** in the race profile:

- the start buttons start nothing until every lane asked is ready: the race views say "No start: not every driver is ready", as for any start button that cannot start;
- **Start** on the Race page (and **Enter**) asks "Not everyone is ready (Lane 2 waits) – start anyway?". **Start anyway** starts, and the log of commands keeps "Started anyway (lane 2 not ready)".

## Pauses and chaos

A pause stops the race. The track power goes off and the start lights show yellow. A run pauses when:

- you click **Pause**, or press **Space** or **Esc**;
- someone calls chaos;
- a device the run cannot go on without loses its connection.

What happens to the lap under way during a pause, and to the clock of a time race, is set in the race profile's **Race** tab under **On pause**:

| Setting | Choices |
|---|---|
| **Running lap** | **continues** or **starts again** |
| **Clock in a time race** | **runs on** or **stops** |

### Chaos

Chaos is a pause that anyone may call, for example after a crash on the track:

- with a chaos button at the track: one per lane, one that several lanes share, or buttons without a lane, e.g. for a marshal;
- from a phone with the chaos button view, without a login.

Chaos is announced with the lane's driver, if the button belongs to a lane, and with all their drivers if several lanes share it, e.g. "Chaos: Anna and Ben". Only race control resumes: click **Resume**.

A chaos input in the track profile can also be a switch:

- While any chaos switch is on, the race stays paused and race control cannot start or resume. The **Race** page says "Chaos switch on: … The race goes on once it is off."
- Once the last switch is off again, a pause that a switch made ends by itself, with the start lights if the race profile uses them before resuming. It does not end by itself while a device the race needs is missing or a firmware update runs: then race control resumes once the device is back.

The race profile can give an automatic penalty for pressing the lane's own chaos button (see [Penalties and corrections](penalties-and-corrections.md)).

### When a device is lost

The track profile says for each device what its loss does: **Pause the run** or **Only warn**.

- The main device, or a device set to **Pause the run**: when it loses its connection, the run pauses and "Connection to the controller lost" is announced.
- A device set to **Only warn**: its loss is just logged, and the **Race** page says which devices the run goes on without.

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

Single lanes can also lose their power while the others drive, where each lane has a relay. A relay that several lanes share stays on until none of them should have power (see [A relay for several lanes](track-profiles.md#a-relay-for-several-lanes)):

- **At the finish**: with **Switch a lane off once its driver has finished** in the race profile, a lane goes off that many seconds (**Delay (s)**, 2 by default) after its driver's finishing pass. This works in races, heats, a qualifying with everyone at once or in groups and practice with a time limit;
- **In a knock-out race**: when its driver goes out;
- **In a tournament bracket**: the lane left unused;
- **At a driver change**: if the race profile keeps the lane briefly without power (see [Driver changes in a run](drivers-cars-teams.md#driver-changes-in-a-run)).

The standings mark such a lane with **Power off**.

## Sensor bounce

If a lane's start/finish sensor keeps throwing passes away as too soon, the **Race** page says "Lane … sensor bounces: raise the minimum lap time or check the sensor." The race views show nothing of it.

- How many passes that takes is set in the track profile (**Bouncing sensors** under [General](track-profiles.md#general)).
- The race profile can turn the notice off.

## After a crash

SlotPilot keeps every run in its database as it goes. If the service stops during a run, for example after a crash or a power cut, the run is not lost.

When the service is back, the **Race** page shows **Interrupted race found**, with the kind, the profiles, when the run began and the race time it stopped at. The track power stays off meanwhile.

- Click **Continue (paused)** to go on where the run stopped. It comes back paused; click **Resume** when the cars are ready.
- Click **Discard** to throw the run away. SlotPilot asks first; heats of it already saved are deleted.

Results of runs and heats that ended before the crash are saved in any case.

> **Note:** While a run waits to be recovered, the race views link to the **Race** page instead of offering **Start**, since a new start would throw that run away.
