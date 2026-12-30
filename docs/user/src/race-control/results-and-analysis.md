# Results and analysis

This page helps you find the results of past runs, print and export them, read a run's event log and lap time analysis, and play a saved run again on the displays.

- [The results page](#the-results-page): the list, a result and its buttons
- [Consistency rating](#consistency-rating) and [exports](#exports)
- [Event log of a run](#event-log-of-a-run), [lap time analysis](#lap-time-analysis) and [sector times and top speeds](#sector-times-and-top-speeds)
- [Replays](#replays) on the displays

## Saved results

SlotPilot saves every run that ends with a result: practice, qualifying, races and mini races, and in a race in heats each heat and the overall result.

- When race control ends a run early, e.g. with **End race**, it is saved as it stands.
- A run that race control discards leaves no result.

A saved result keeps:

- all lap times;
- the penalties and lap corrections;
- pit stops, tires and rain, where the race profile used them;
- sector times and top speeds, where the track measures them;
- each driver's reaction time after a start through a start mode (see [Reaction times](start-lights.md#reaction-times));
- the event log of the run.

Results are public: everyone can read, print and export them without a login.

Records, statistics, race series and race days are all worked out from the saved results (see [Records, statistics and certificates](records-statistics-certificates.md)). So a penalty given afterwards or a result deleted counts there at once.

## The results page

Open **Public** → **Evaluation** → **Results**. The list shows every saved result, newest first, with the columns **Driven**, **Run**, **Track**, **Race profile**, **Winner** and **Entries**. **Run** names the run, after its name if race control gave it one (see [Naming a run](practice-qualifying-race.md#naming-a-run)).

- The results of one run stay together, e.g. the heats of a race in heats and its overall result.
- Type into the search field to find a driver, a track or a race profile.
- Click a column heading to sort by it.

![The results list with a race in heats at the top: its overall result, the final and the two heats, each with the track, the race profile, the winner and the entries.](../images/race-control/results-list.png)

Click a run anywhere in its row to open its result (the keyboard and the middle mouse button use the run's name, a link). Each row also has an icon to open the [certificates](records-statistics-certificates.md) and, for race control, one to delete the result.

### A result

A result of a [race day](series-and-race-days.md) shows **Part of race day** with the day's name above its buttons; the name opens the day's overview. That is the result that counts for a section of the day: for a race in heats its overall result and its heats. A result that a repeated section replaced, and the results of a deleted race day, show no race day.

The heading names the run: the name race control gave it, if any, and the kind of run, e.g. "Club race December · Heat 3", else the kind of run alone, e.g. "Race in heats: heat 3".

Race control renames the run under the facts: change **Name of the race** and click **Save**. Empty it and save to take the name away; the results are then titled by the kind of run again. The name is the run's, so all its results change: the heats of a race in heats and its overall result. On the [certificates](records-statistics-certificates.md#texts) it is the **Event** until texts are kept with the result.

The top of a result shows when it was **Driven**, the **Track**, the **Race profile** with the race's length, and the **Series** it is assigned to. Below is the classification:

- **Pos.**, **Lane**, **Driver** and **Car**: a disqualified driver is marked "(DSQ)", a driver who did not reach the finish of a race "(not finished)" (not in a race that ends with the [metre lap](practice-qualifying-race.md#the-metre-lap)). For a team, the laps of each driver show below its name.
- **Laps**, **Time** and **Best**: laps taken off by a penalty show in brackets beside the laps.
- **Penalty**: the time penalties added.
- **Start gap**: only in a [pursuit race](race-formats.md#racing-it), how long after the first green each driver got their own, pauses not counted. The **Time** counts from the first green, so it includes the gap.
- **Reaction**: only after a start through a start mode, each driver's reaction time at the start, the best highlighted (see [Reaction times](start-lights.md#reaction-times)).
- **Pit stops**: only when a driver made one; the tooltip lists how long each took.
- **Spread (ranking)** in a consistency race, and **Knocked out** in a knock-out race, with the lap and time each driver went out.
- **Consistency**: each driver's consistency rating (see [Consistency rating](#consistency-rating)).

Further down, as far as the run has them:

- the **Tournament bracket** of a race with one, and the **Standings after this heat** of a heat;
- **Penalties** and **Lap corrections**, with the forms race control uses to give or take back one after the run (see [Penalties and corrections](penalties-and-corrections.md)); in a heat they change the [overall result](penalties-and-corrections.md#a-race-in-heats) too;
- **Lap times**: every lap of each driver, the best one highlighted, and in a qualifying a driver drove in several groups, the laps under each group and its lane; in a practice whose drivers [took turns](practice-qualifying-race.md#taking-turns-in-practice), under each stint of a driver and its lane;
- **Sector times and top speed** (see [Sector times and top speeds](#sector-times-and-top-speeds));
- **Pit stops**: each stop with its race clock, lap and length;
- **Tires and rain**: when it rained, and per driver the tire changes, tire penalties and the laps on worn or wrong tires (see [Fuel and pit stops](fuel-and-pit-stops.md));
- **Events (without passes)**: the event log of the run without the single passes, in a qualifying whose drivers take turns with the group or run each belongs to.

![A saved race result titled with the name of the race, with the buttons for printing, certificates, exports, the analysis, the event log and the replay at the top, the field to change the name, and the classification below.](../images/race-control/results-race.png)

### Buttons of a result

The buttons at the top of a result:

- **Back to the list**.
- **Print / PDF**: prints the result without the buttons; save it as PDF in the browser's print dialog. It prints light on white paper, also from the dark colour scheme, with the [logo for printouts](#logo-for-printouts) at the top right; a theme does not print. The logo shows only on paper.
- **Certificates**: opens the [certificates](records-statistics-certificates.md) of this result.
- **JSON**, **CSV** and **Sectors as CSV**: download the result (see [Exports](#exports)).
- **Analysis**: opens the [lap time analysis](#lap-time-analysis).
- **Event log**: opens the [event log](#event-log-of-a-run) of the run.
- **Play on all displays** and **Play in a race view**: replay the run (see [Replays](#replays)).
- **Delete** (race control): deletes the result after a question. It is gone from the records, statistics and series at once.

The overall result of a race in heats has no **Analysis** and **Event log** of its own; open them from its heats.

![A saved race as it prints from the dark colour scheme: light on white paper, the logo for printouts at the top right and the name of the race in the title, below it the classification, the penalty, the lap correction and the lap times of each driver, without buttons.](../images/race-control/results-print.png)

### Assigning a result to a series

Race control assigns a race, the overall result of a race in heats or a qualifying to a race series right on its result:

1. Choose the series in **Assign to series**.
2. Choose the **Race day** (or **Next open one**).
3. Click **Assign**.

The cross beside a series under **Series** at the top (**Take out of the series**) takes it out again.

The final race of a race day of the series goes there by itself. See [What counts for the series](series-and-race-days.md#what-counts-for-the-series).

## Imported results

Results from another race program (see [Data import](../operations/data-import.md)) are marked **imported** in the list. They are shown, printed, exported and replayed like the others, as far as the old program knew them: single lap times, the lane or the driver may be missing.

A driver nobody knows shows as **Unknown** in results, printouts, certificates, records and replays. The CSV files leave the driver empty.

Results that came with a series from another club, or from its result file, are marked the same way, with the name and logo of its track (see [A series at several tracks](series-at-several-tracks.md)).

## Consistency rating

Every result rates how evenly each driver lapped: the standard deviation of the lap times, in seconds. Smaller is more even.

The rating leaves out:

- the first lap;
- laps with a pit stop, a pause, chaos or a lost connection;
- outliers: laps more than 50 % slower than the driver's median lap (the threshold is a setting, see below).

A driver is rated from 5 laps counted. The column says how many laps were left out.

The lap time analysis names the most consistent driver of the run, and the statistics show each driver's consistency over time.

In a consistency race the drivers are placed by a spread of their own, shown in **Spread (ranking)**. It leaves out only each run's first lap and adds time penalties. Set it up in the [race profile](race-profiles.md).

### The Results & printing page

Administrators set the outlier threshold, whether free driving counts and the logo for printouts under **Admin** → **Appearance & output** → **Results & printing**:

![The Results & printing page with the outlier threshold and its example, the box Count free driving, and below them the logo for printouts with its preview and the buttons to choose and remove it.](../images/race-control/result-settings.png)

| Setting | What it does | Default |
|---|---|---|
| **Outliers in the consistency rating from (% slower than the median)** | Laps more than this much slower than the driver's median are left out of the consistency rating, 1 to 1000. The page shows an example. | 50 |
| **Count free driving** | Whether laps driven while no run is under way go into the lap log, without a driver (see [Free driving](lap-log.md#free-driving)). | on |
| **Logo for printouts** | The logo at the top of printed results, race days, series and the guests' sign-up notice, and on the certificates. | none |

Click **Save** to keep them. The threshold applies to every result at once, also to results saved before. The consistency race itself leaves no outliers out.

#### Logo for printouts

Printouts show one logo, the first of these that there is:

1. the logo for printouts;
2. the track profile's logo (see [Track logo](track-profiles.md#track-logo)): for a saved result the logo of the track it was driven on, for race days, series and the sign-up notice that of the chosen track profile. A race day at another club shows the logo of that club's track, if it came with the [series package](series-at-several-tracks.md);
3. the logo of the theme set for the displays, in its version for light pages (see [Themes](../operations/themes-and-extensions.md));
4. the SlotPilot logo.

A logo that cannot be loaded, say of a deleted track profile, gives way to the next.

To set it:

1. Under **Logo for printouts**, click **Choose logo** and choose an image file (JPEG, PNG, WebP, HEIC or SVG). The preview shows it.
2. Click **Save**.

**Remove logo** and **Save** take it off again; printouts then show the next logo of the list above. Without a logo for printouts, the page says what is printed now, with a small preview: the logo of the chosen track profile, the theme's logo or the SlotPilot logo.

The logo for printouts is part of backups. Restoring a backup made before it existed removes it.

## Exports

A result downloads in three files:

- **JSON**: the whole result, as SlotPilot keeps it. Another SlotPilot can import this one result into a race series (see [Importing a result of another installation](series-and-race-days.md#importing-a-result-of-another-installation)).
- **CSV**: one row per driver, best first, with the place, lane, driver, car, laps, time, best lap, penalties, pit stops, team and its drivers, the consistency rating, the track with its ID and one column per lap. Knock-out races, brackets and races with tires add their own columns, a run with reaction times the column `reaction_s`, a [pursuit race](race-formats.md#racing-it) the column `start_gap_s`, and a race ending with the [metre lap](practice-qualifying-race.md#the-metre-lap) the column `metre_lap`. The column `laps_off_pace` names the laps whose times do not count (see [The metre lap](practice-qualifying-race.md#the-metre-lap)).
- **Sectors as CSV**: only when the run measured sector times or top speeds. One row per lap with a column per sector, the top speed in metres per second as the model drove it, and in km/h scaled up by the car's scale.

The event log of a run downloads as CSV on its own page (see [Event log of a run](#event-log-of-a-run)). Every CSV uses times in seconds with a decimal point, for spreadsheets.

When race control gave the run a name, such as "Club race December", every file carries it:

- the file name ends in the name, written with lowercase letters, digits and hyphens (`slotpilot-result-12-club-race-december.csv`);
- each CSV begins with a title row holding only the name, before the row of column names;
- the JSON file has it as `name`.

All results of a run share its name, so the heats of a race in heats and its overall result carry the same one. Deleting the last result of a run deletes its name too.

> **Note:** Names come from guests too. A field that a spreadsheet would read as a formula (beginning with `=`, `+`, `-` or `@`) gets a `'` in front, so it stays text.

## Event log of a run

The event log lists everything that happened in a run, with the race clock, the lap and the lane:

- every pass at start/finish and what became of it: counted, or not counted and why (under the minimum lap time, paused, already finished, tank empty, before the own green in a pursuit race, …);
- race control's commands: start, pause, resume, end, discard, restart, and who gave them;
- the start lights, the track power, chaos buttons and switches, lost and restored connections to the track's devices;
- penalties and lap corrections given and taken back, and who did it;
- refuelling, the refuel points, timing points, speed traps and the race events (best laps, lead changes, the final lap, the finish, fuel warnings, each driver's reaction time, each lane's green in a pursuit race, …).

What happened before the start, such as the countdown of the start lights or a false start, shows with a negative race clock.

To open it:

- for the run under way: **Public** → **Evaluation** → **Event log**. It follows the run live. Outside a run it says so; open saved runs from the results.
- for a saved run: **Event log** on its result, or **Full event log** in its analysis.

![The event log of a saved race filtered to passes that were not counted, showing one pass rejected as under the minimum lap time.](../images/race-control/results-event-log.png)

Narrow the list down with the filters:

- **Kinds**: **Passes**, **Race control**, **Penalties**, **Corrections**, **Chaos and connection**, **Start lights**, **Track power**, **Fuel**, **Sectors and speed** and **Race events**.
- **Only passes not counted**: finds missed or bouncing laps quickly.
- **Lane**, and **Device** when the run used several devices. Events from a device name it after the text, e.g. "connection lost · Relay board".

The columns are **Race clock**, **Lap**, **Lane**, **Event**, **Details** and **By**. A qualifying whose drivers [take turns](practice-qualifying-race.md#the-groups) also has **Group** or **Run**, which says in which one it happened; the race clock starts anew with each. **By** names who gave a command, a penalty or a correction; these names are public like the result itself.

A saved run's log has the buttons **Analysis** and **Event log as CSV**.

Race control's commands of every run, also of runs thrown away and results deleted, are kept in a separate log for race control and administrators (see [Race control log](../operations/logs.md#race-control-log)).

## Lap time analysis

The analysis shows a saved run as charts and figures. It is a page of its own, not a race view.

Open it with **Analysis** on a result or in a saved run's event log, or with **View run** on the **Records** page.

![The analysis of a race on four lanes, with the lap time chart of each lane and the most consistent driver below it.](../images/race-control/results-analysis.png)

It shows:

- **Lap times per lap**: a chart with one line per lane in its colour, each lane's best lap marked. After a qualifying in groups, drivers who share a colour have lines dashed differently, as the names above the chart show. Laps with a pause or chaos are shaded.
- **Most consistent driver**: the driver with the smallest consistency rating, among those rated and not disqualified.
- A card per driver:
  - **Best lap**, **Average** (without disturbed laps: a pause, an off, a refuelling stop), **Consistency (±)** with the laps left out, and **Laps**;
  - **Pit stops** with their total length, where there were any;
  - **Ideal lap**, the best time of each sector (**Best S1**, **Best S2**, …) and the **Top speed** with its lap, where the track measures them;
  - **Sector times per lap**, which opens and closes.
- **Events**: the race events with their lap, such as best laps, reaction times, lead changes, pit stops, fuel and tire warnings, rain, penalties and corrections. **Full event log** opens the whole log.

## Sector times and top speeds

Where the track profile has timing points or a speed trap for a lane (see [Track profiles](track-profiles.md)), SlotPilot times each sector of every lap and the top speed per lap:

- **Sector times**: from start/finish to the first timing point, from timing point to timing point, and from the last one back to start/finish. A sector across a pause does not count.
- **Top speed**: from a speed trap of two sensors, or a sector of known length.
- **Ideal lap**: the sum of a driver's best sectors, once every sector was timed.

Speeds show in km/h, scaled up by the race profile's scale, else the car's; without a scale they are the model's own.

You find them:

- in the result under **Sector times and top speed**, a table per driver with the best time of each sector highlighted, and its ideal lap; download them with **Sectors as CSV**;
- in the [analysis](#lap-time-analysis);
- on the **Records** page, as the best sector times per lane and the top speeds per driver (see [Records](records-statistics-certificates.md));
- in the event log, kinds **Sectors and speed**;
- live in race control, and as the event "Top speed" when a driver beats the top speed of the run.

## Replays

A saved run plays again in the race views as it was driven: its laps, pauses, start lights, fuel and tires, announcements and the winner screen at the end.

The overall result of a race in heats plays its heats one after the other with the finish screen of each heat between them.

![The TV big screen during a replay at twice the speed, with "Replay · 2×" at the top and the replay bar with pause, position and speed buttons at the bottom.](../images/race-control/results-replay.png)

On a result:

- **Play on all displays** (race control): every open race view plays the run.
  - It works only while no run is under way ("A replay on all displays is only possible while no run is under way.").
  - A start, or the start lights, ends it at once.
- **Play in a race view**: choose the design in the list beside it and click the button. The replay opens in a new tab on this display only, also while a run is under way.
  - Copy its link to play it on another display. The link remembers where the replay stands, so a reload goes on there.

While a replay plays, the race views say "Replay · 1×" (or the speed) at the top. The replay bar at the bottom has:

- **Play** or **Pause**;
- a slider to jump;
- the speeds 1×, 2×, 4× and 8×;
- **End replay**.

A replay on all displays is steered from the bar in race control, on the **Race** page and on the **Results** page. On the displays, the bar shows for race control while the mouse moves or the replay is paused.

The views built in make room for the notice at the top and for a bar that stays, and draw everything a little smaller; layouts of your own make room for the bar alone. A bar that shows only while the mouse moves lies over the bottom edge, as it always does on views of plugins.

> **Note:** During a replay the views show no race control buttons and no slide show, and the chaos and pause buttons call nothing. Announcements and tones play only at 1×.
