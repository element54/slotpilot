# Your first race with the simulator

This page helps you run a first practice and a first race without any track hardware. The simulator that comes with SlotPilot stands in for the track: keys on your keyboard play the cars passing the start/finish line.

It takes a few minutes: create the administrator, put two drivers on the lanes, run a practice and a race, and watch it on a race view.

## What you need

- SlotPilot installed and started (see [Installation overview](installation.md)).
- A browser on the same computer, or on another device in the network.
- A keyboard. The simulator's keys work on the **Race** page only.

## Create the administrator

On the very first visit, SlotPilot shows only the **Create administrator** page.

1. Open SlotPilot in the browser, e.g. `http://localhost:8080`.
2. Create the first administrator as [The first administrator](../operations/users-and-tokens.md#the-first-administrator) describes.

You are now logged in as administrator and see the **Race** page, where race control sets up and runs every run.

![The Race page in setup right after the first login, with the default track profile "2 lanes" and the race profile "10 laps" on the left and the two lanes without drivers on the right.](../images/getting-started/first-race-setup.png)

## The default profiles

A fresh installation comes with one track profile and three race profiles, so you can start at once:

| Profile | What it is |
|---|---|
| Track profile **2 lanes** | Two lanes (blue and red) on the simulator, a minimum lap time of 1.5 s per lane, cars on the grid past the line. |
| Race profile **10 laps** | A lap race over 10 laps. |
| Race profile **50 laps** | A lap race over 50 laps. |
| Race profile **5 minutes** | A time race over 5 minutes; when the time is up, everyone finishes the lap under way. |

All three race profiles use fuel (2.5 % of the tank per lap) and the five-light start before races and qualifying; the race profile's **Start lights** tab chooses another start mode for each, such as a traffic light, a drag tree or a Le Mans start (see [Start modes](../race-control/start-lights.md#start-modes)). What profiles are and how you change them: [Track profiles](../race-control/track-profiles.md) and [Race profiles](../race-control/race-profiles.md).

> **Note:** SlotPilot creates these profiles only when it finds no profiles of that kind, so they do not come back once you have deleted them and made your own.

## Put two drivers on the lanes

1. In the menu, open **Public** → **Race**.
2. Choose **2 lanes** under **Track profile**.
3. Under **Drivers and cars**, type a name into the **Driver** box of lane 1 and choose **Enter "…" as a guest** in the list.
4. Do the same for lane 2.

The drivers stay for every run you set up from now on, until you take them off (see [Choosing the drivers](../race-control/practice-qualifying-race.md#choosing-the-drivers)).

This is the quickest way: SlotPilot makes a driver of each name, marked as a guest. For the people who race with you regularly, open **Race control** → **Drivers**, where **New driver** also takes a photo and more, and **Make a regular driver** takes the mark off a guest. Then you only choose them in the box.

Cars are optional. To add one, open **Race control** → **Cars**, click **New car**, enter a **Name** and click **Save**; then choose it under **Car** for the lane.

More on drivers, cars and teams: [Drivers, cars and teams](../race-control/drivers-cars-teams.md).

A lane without a driver is not waited for (see [Setting up a run](../race-control/practice-qualifying-race.md#setting-up-a-run)).

## Drive the simulator

While the simulator is the track, these keys work on the **Race** page for race control and administrators:

| Key | What it does |
|---|---|
| **1**, **2** | A car of lane 1 or 2 passes the start/finish line. Hold the key to keep the car standing on the sensor, e.g. to refuel. |
| **Alt** + **1**, **2** | The car of lane 1 or 2 stands at its refuel sensor or in its refuel zone while you hold the keys, on lanes that have one (see [Refuel point](../race-control/track-profiles.md#refuel-point)). |
| **Q**, **W** | Lane 1 or 2 passes its next timing point, on lanes that have timing points (see [Timing points and speed trap](../race-control/track-profiles.md#timing-points-and-speed-trap)). One key per lane along the top letter row. |
| **Shift** + **1**, **2** | Presses the chaos button of lane 1 or 2, which pauses the run. |
| **Shift** + **0** | Presses a chaos button that belongs to no lane. |
| **S** | Holds the simulator's start button long enough: it starts or resumes as a start button at the track does (see [Starting by a button at the track](../race-control/practice-qualifying-race.md#starting-by-a-button-at-the-track)). |
| **Z**, **X** (**Y**, **X** on a German keyboard) | Presses the ready button of lane 1 or 2 (see [Ready to start](../race-control/practice-qualifying-race.md#ready-to-start)). One key per lane along the bottom letter row. Only lanes with a ready button in the track profile have one; those of the track profile **2 lanes** have none. |

The race control shortcuts work too: **Enter** starts, **Space** pauses and resumes, **Esc** pauses, and **?** shows all keyboard shortcuts (see [Keyboard shortcuts](../race-control/practice-qualifying-race.md#keyboard-shortcuts)).

The page reminds you with "Simulator: keys 1–2 for passes, ? for all keyboard shortcuts".

> **Note:** Each lane has a minimum lap time, 1.5 s in the default track profile. A pass sooner than that after the last one counts as a bouncing sensor and is thrown away, so don't press a key faster than that.

## Run a practice

1. On the **Race** page, choose **Practice** under **Kind** and **10 laps** under **Race profile**. Practice uses the practice settings of the race profile: in the default profiles it has no time limit and is ranked by the best lap.
2. Click **Start**. Practice starts at once, without start lights.
3. Press **1** and **2** now and then. The standings show the laps, the last and the best lap time of each driver, and the fuel left in each tank.
4. Hold a key down for a few seconds: that car stands on the start/finish sensor and refuels.
5. Click **End practice** and confirm with **End practice**.

The practice is over and saved as a result. Click **Set up next** to go back to setup.

## Run a race

1. Choose **Race** under **Kind** and **10 laps** under **Race profile**.
2. Click **Start**. The start lights count down: five red lights come on one by one and go out after a short random wait. That is the start.
3. Wait for the lights to go out before you press a key. A pass while the lights are red is a false start, and the default race profiles call the start off.
4. Press **1** and **2** until both cars have driven 10 laps. With the grid past the line, the first pass after the start completes lap 1.
5. Try a pause: press **Space** (or click **Pause**), then **Space** again (or **Resume**).

Once both drivers have finished, the race is over. The other buttons while a race runs:

- **End race** ends it early with the standings so far as its result.
- **Restart race** throws the standings away and goes back to setup, so the race starts again from scratch when you click **Start**.
- **Discard race** throws it away without a result.

Details: [Practice, qualifying and race](../race-control/practice-qualifying-race.md).

![The Race page during a race on the simulator, with the command bar above, the standings of both lanes with the buttons for a penalty and a correction at each row, the list of penalties and corrections beside them, and the hint line with the simulator keys below.](../images/getting-started/first-race-running.png)

## Watch it on a race view

Race views are the screens for the audience and the drivers. To see one next to race control:

1. Open a second browser window.
2. In the menu, open **Public** → **Set up a display**, on the **Set up a view** tab choose e.g. **TV big screen** and click **Open display**.

Keep pressing the keys in the window with the **Race** page. When the race is over, the race view shows the winner screen with the podium until you click **Set up next** on the **Race** page.

More views and how to set up a display: [Race views and presets](../race-control/race-views.md).

## Look at the results

1. In the menu, open **Public** → **Evaluation** → **Results**. Every finished run is saved there, your practice too.
2. Click the race's row. You see the places, laps, times and every lap time of each driver.

From a result you can open its **Analysis** and **Event log**, print it (**Print / PDF**), export it as **JSON** or **CSV**, and print **Certificates**. See [Results and analysis](../race-control/results-and-analysis.md).

## Next steps

- Connect your track: [Hardware](../operations/hardware.md), then create a track profile for it in [Track profiles](../race-control/track-profiles.md).
- Set the rules of your races: [Race profiles](../race-control/race-profiles.md).
- Let guests sign themselves up with their phones: [Guest sign-up by QR code](../race-control/guest-sign-up.md).
