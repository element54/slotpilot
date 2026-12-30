# Records, statistics and certificates

This page helps you look up the lap records of your track, follow how drivers, cars and teams do over time, and print certificates for a result.

- [Records](#records): the track record, the best laps and ghost laps
- [Statistics](#statistics): figures per driver, car and team, two drivers compared, and how much went on at the track
- [Certificates](#certificates): one page per driver or team to print

Records and statistics come from the saved results (see [Results and analysis](results-and-analysis.md)). There is nothing to keep up by hand: a new result, a penalty given afterwards, a lap correction or a result deleted counts at once.

Both pages are public, so drivers can look themselves up without a login.

## Records

### The records page

Open **Public** → **Evaluation** → **Records**. It shows the records of one track profile, at first the one chosen in race control. With results on several tracks, choose another under **Track**.

![The Records page with the track record at the top and the best lap of each driver on the Drivers tab.](../images/race-control/records.png)

At the top stands the track record with its driver, car and lap time. **View run** opens the [analysis](results-and-analysis.md) of the run it was driven in.

Below it, the **Best laps** in tabs:

- **Drivers**, **Cars** and **Lanes**: the best lap of each driver, each car and each lane, with how far it is off the track record.
- **Sectors**: the best time of each sector per lane, where the track has timing points.
- **Top speed**: the highest top speed of each driver, where the track measures it.

Each row names the run, its date and the lap ("–" if the lap's number is not known); a click on the row opens the run's analysis.

What counts for the records:

- every counted lap of practice, qualifying, races, mini races and heats, as corrected by race control;
- not the laps of disqualified drivers;
- not results imported from another SlotPilot, e.g. with a [series package](series-at-several-tracks.md), which count for their series and the statistics only;
- laps from a [data import](../operations/data-import.md#records-and-statistics) only if an administrator said so for the track; then also the best lap of a result that has no single lap times;
- of two equal times, the older one keeps the record.

A team's laps count for the driver who drove them.

### A new track record during a run

When a lap beats the track record:

- the race views announce it ("Track record");
- the run's event log keeps it;
- the [winner screen](race-views.md) shows "New track record" with the time it beat.

On a track without saved laps there is no record to beat yet, so the first run announces none.

### Ghost laps

The driver cockpits and the phone view can show a ghost lap in practice and qualifying: a bar fills in the time of a reference lap. The reference may be the track record or the driver's own best lap on the track from the records.

You switch it on per display; see [Ghost lap](race-views.md#ghost-lap).

Other programs get the same laps from `GET /api/records/ghosts?track=<id>`: the track record and each driver's best lap on that track, with their sector times (see [API](../reference/api.md)).

## Statistics

Open **Public** → **Evaluation** → **Statistics**. It counts what drivers, cars and saved teams achieved in the saved results, and how much went on at the track.

![The Statistics page on the Drivers tab, with the period, track and series filters at the top and a table of the teams below the drivers.](../images/race-control/statistics.png)

### Filter

The filter above the tabs applies to everything on the page, also to [Activity](#activity):

- **Period**: **All**, **This month**, **Last month**, **This year**, **Last year**, **Last 12 months**, or **From – to** with two days (both days count whole).
- **Track**: **All tracks** or one track profile. The track of a result imported from another SlotPilot is listed by its own name. If another track has the same name, it gets a number, such as "Club track (2)".
- **Series**: **All results** or only the results of one race series. Shown when there is a series.

### Drivers, cars and teams

The tabs **Drivers** (with the saved teams below, under **Teams**) and **Cars** list everyone with results:

| Column | What it counts |
|---|---|
| **Races** | Races, mini races and races in heats as a whole; not single heats, practice or qualifying. |
| **Wins**, **Podiums** | Places 1, and 1 to 3, in races of more than one driver. A disqualified driver has no place, and those behind move up. |
| **DSQ** | Races in which the driver was disqualified. |
| **Laps** | Every lap driven, in every kind of run, practice and qualifying too. |
| **Best lap** | The best lap on the chosen track; only when a **Track** is chosen. Of a result from a [data import](../operations/data-import.md#records-and-statistics) without single lap times, the best lap it names counts. Imported times too short to be real ones are left out. |

Teams in the figures:

- A team's place counts for each of its drivers.
- For drivers, the tooltip on a figure says how much of it they drove in a team ("in a team: …").
- A saved team has figures of its own.

Click a row (or the name in it) to open its page:

- The figures above, and the **Best reaction** and **Mean reaction** at the start, as soon as there are reaction times (see [Reaction times](start-lights.md#reaction-times)). They follow the filter:
  - they come from races, mini races, heats and qualifying started through a start mode, never from the overall result of a race in heats;
  - a team's reaction counts for the driver who started; a car and a saved team count the reactions of their starts;
  - a disqualified driver's reaction does not count, nor do results saved before reaction times were kept or results imported from another installation.
- **Best lap per track**, with its lane, car (or driver) and the run: titled as in the results list, with the name race control gave the run (e.g. "Club race December · Heat 3"), else by the kind of run, and when it was driven. The title opens the run's [analysis](results-and-analysis.md#lap-time-analysis).
- **Development of the best lap**: choose a track and a lane; the chart shows the best lap of each race day and the best so far.
- **Consistency** (drivers only): the spread of the lap times per race day, the mean of the runs the driver drove alone and that were rated, with the number of rated runs. Smaller is more even (see [Consistency rating](results-and-analysis.md)).
- **Cars driven** and **Teams** of a driver, **Driven by** for a car, **Drivers of the team** for a team.

**Back to the overview** goes back to the list. The **Drivers**, **Teams** and **Cars** pages of race control also link each row to its statistics.

### Comparing two drivers

On the **Compare** tab, choose **Driver 1** and **Driver 2**:

- **Duel record**: who placed ahead how often, from the races both drove, on their own or in a team, but not in the same team. A disqualified driver comes after anyone placed; two disqualified drivers or equal places decide nothing.
- Their figures side by side, also the best lap on each track.
- Both developments of the best lap in one chart.

### Activity

The **Activity** tab shows how much went on at the track:

![The Activity tab with the totals of the year beside those of the year before, the chart of the laps per month and the lists of the drivers.](../images/race-control/statistics-activity.png)

- **Totals:** laps, races, race days, active drivers and the distance driven. With a period chosen, each also says how much more or less that is than in the period before. The line above the totals names the days compared: a month or year still running is compared with as many days of the one before.
- **Laps per month**, or per year for more than three years: how many laps were driven in races, in practice and qualifying, and in free driving. Point at a bar for its numbers, or open **As a table**.
- **Most laps**, **Most race days** and **Longest winning streak:** the first ten each. A click on a name opens the driver's statistics.
- **Highlights of the track:** the day with the most laps, the race with the most starters and the closest finish. The races link to their results.

What counts:

| Figure | What it counts |
|---|---|
| **Laps** of the track | Every lap in the [lap log](lap-log.md), also of runs discarded or restarted and from [free driving](lap-log.md#free-driving). With a **Series** chosen, only the laps of its runs. |
| **Laps** of a driver | Only laps that counted in a result, practice and qualifying included, as on the **Drivers** tab. |
| **Race days** | Days with at least one race. Practice alone makes no race day. |
| **Active drivers** | Drivers with a race or a lap that counted. |
| **Distance** | The laps times the length of their lane, as it was when they were driven, else as it is today. |
| **Winning streak** | Wins in a row in the races the driver took part in, from two on. Races driven alone do not count; wins in a team do and are named ("in a team: …"). **still running** marks a streak that has not ended yet. |
| **Closest finish** | The least time between places 1 and 2 after as many laps. |

Laps on the simulator and results imported from another SlotPilot do not count here; laps and results from a [data import](../operations/data-import.md) do. While cars drive, new laps may take half a minute to show.

The distance needs the **Lap length (cm)** of the lanes in the [track profile](track-profiles.md#lanes):

- Without any, there is no distance, and administrators see a hint. Enter the lengths, and the laps driven before count too.
- "about" stands before a distance if the lane of some laps or its length is not known. They count with the mean of the track's lanes.
- Laps on a track without any length are left out, and the page says how many.

## Certificates

Certificates print one A4 page per driver or team of a saved result, ready for the printer or as PDF. The page is upright, or on its side for a design of your own made that way.

### Printing certificates

1. Open the result on **Public** → **Evaluation** → **Results** and click **Certificates**, or click the certificate icon in the result's row of the list.
2. Choose a **Design**.
3. Check the **Texts** (see below).
4. Under **For whom**, tick the drivers or teams that get one. **All**, **Places 1–3** and **None** tick or untick them all at once.
5. Click **Print / PDF**. Print them, or save them as PDF in the browser's print dialog.

At first places 1 to 3 are ticked (1 to 4 in a tournament bracket), without disqualified entries. The page shows how many certificates it prints. **Back to the result** leaves it.

![The certificates of a race, with previews of the five designs that come with SlotPilot and one of the club's own, across, the texts to fill in and the drivers to print them for.](../images/race-control/certificates.png)

### Designs

Five certificate designs come with SlotPilot: **Classic**, **Motorsport**, **Minimal**, **Retro** and **Kids**. After them come your club's own, sorted by name: made in the editor or uploaded in a package (see [Certificate designs](../operations/certificate-designs.md) and the [Certificate format](../reference/certificate-format.md)). Each design shows a small preview, upright or on its side; pointing at the preview of a design of your own names it. A design of your own with a problem is not offered.

![The certificates of a race printed in a design of the club's own, across, with the design chosen among the previews of the five designs that come with SlotPilot.](../images/race-control/certificates-own.png)

SlotPilot remembers the design race control chose last and offers it first next time. If that was a design of your own that has since been deleted or has a problem, **Classic** is offered instead; once the design is back and fine, it is offered first again.

Pictures on a certificate:

- Every design shows a logo: the design's own logo first, if it brings one, else the [logo for printouts](results-and-analysis.md#logo-for-printouts) and the logos after it. The track logo among them is that of the track a result was driven on; for a series or a race day it is that of the chosen track profile, for a race day at another club that of its track. The designs that come with SlotPilot carry no SlotPilot logo or lettering of their own.
- **Motorsport** also shows the driver's photo and the car's image.
- They are printed as they are now, also for an older result. A field that shows nothing, such as a missing photo, leaves its space empty, unless the fields below it follow it and move up, as in the designs that come with SlotPilot (see [Fields that follow others](../reference/certificate-format.md#fields-that-follow-others)).

What a certificate lists depends on the run:

| Run | Listed |
|---|---|
| Race | The laps, the total time, the best lap and the lane (or the heats in the overall result of a race in heats). |
| Practice and qualifying | The best lap, the laps and the lane. |

### Texts

The **Texts** are filled in from the result:

| Field | Filled in with |
|---|---|
| **Event** | The name race control gave the run (see [Naming a run](practice-qualifying-race.md#naming-a-run)), else the name of the race profile. |
| **Place** | The name of the track. |
| **Date** | The day the run was driven. |
| **Under the signature** | "Race control". **Classic** also writes it above the title; left empty, that line is left out. |

Race control can change them, e.g. to the name of a club evening. The changes are kept with the result as soon as you leave a field, so a reprint later shows the same texts ("The texts are kept with the result.").

**Fill in from the result** puts the texts from the result back.

> **Note:** Without a login you can change them for your own print only.

### Certificates of series and race days

- A race series prints certificates of its table, with place, points, wins and race days. As the date it fills in the last race day driven, so that certificates printed during the season show no day still ahead. Before the first race day is driven, the field is empty. You can change it.
- A race day prints certificates with the place, pole and fastest lap.
- Both show a logo as the certificates of a result do, with the track logo of the chosen track profile; those of a race day at another club show that of its track (see [Designs](#designs)).

See [Series and race days](series-and-race-days.md#printing-exporting-and-certificates).
