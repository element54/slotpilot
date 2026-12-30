# Race series

This page helps you count races over a season in a race series: its race days, its drivers, its points scheme and its table.

A race series has race days, regular drivers and a plan, counts the final race of each race day by a points scheme and shows a table.

Series are under **Public** → **Competitions** → **Series & race days**, in the tab **Series**. Everyone can see them; race control makes and changes them. Click a series in the list to open its page.

1. [Make a series](#making-a-series) with its drivers, its plan and its dates, in one form.
2. [Drive its race days](race-evenings.md#beginning-a-race-day); their results go to the series by themselves.
3. Read [the table](#the-table).
4. At the end of the season, [close, print and export](#closing-printing-and-exporting) it.

## Making a series

1. In the tab **Series**, click **New series**.
2. Enter the **Name** and choose the **Kind**:
   - **Driver series**: takes races without teams.
   - **Team series**: takes only races of saved teams, whose drivers may change from one race day to the next.
3. Open **Points scheme** to change [how it counts](#the-points-scheme).
4. Enter the **Regular drivers** with their cars, or all at once with **Whole club**. Every race day begins with this list.
5. Under **Plan**, take over a stored [plan](race-evenings.md#plans) or put one together. Every race day of the series drives it.
6. Under **Race days**, enter the dates:
   - several at once: the **First date**, the **Rhythm** (**Weekly**, **Every 2 weeks** or **Monthly**, on the same weekday of the month) and the **Number**, then **Enter 6 dates**;
   - or one by one with **Single date**;
   - **Track for all** sets the track in every row. Each row can be changed: its date, a name of its own instead of "Day 1", its track.
7. Click **Save**.

Everything can be changed later with **Change series**; what follows from it holds for the race days still to come. **Add race days** on the page of the series adds more dates.

### The points scheme

1. Choose a template under **Start from**, then change it if you like:
   - **Points by place**: points of the places from the first on, separated by commas. Places beyond get none.
   - **Linear**: the first gets as many points as entries started, each next one less.
   - **Bonus for the fastest lap**, **Bonus for the pole** and **Bonus for taking part**: 0 for none.
2. Set **Dropped results**: how many of each competitor's worst results do not count.
3. Choose what decides **On equal points**:
   - **More wins, second places, …, then the last race day both drove**;
   - **The better place on the last race day both drove**;
   - **Share the place**.

The templates that come with SlotPilot are:

- **Grand prix (25-18-15-12-10-8-6-4-2-1)**;
- **Linear (first gets as many as started)**;
- **Club (10-8-6-5-4-3-2-1)**.

Click **Save as template** to keep a scheme of your own for later series.

> **Note:** A series keeps its own copy of the points, so changing or deleting a template changes no series.

## Assigning results

Each race day counts one race and may count one qualifying for the pole bonus. A race in heats counts with its overall result. Practice and mini races never count.

- **A single race**: once it is saved, on the result's page under **Results**, choose the series under **Assign to series** and click **Assign** (see [Results and analysis](results-and-analysis.md)).
- **A race day of the series**: its final race and the qualifying before it go to the series by themselves (see [Race days and tournaments](race-evenings.md)).

A single race assigned to a series without a free race day gets a new one, dated the day of the run.

**Take out of the series** beside a result in the list of **Race days** removes it; the result stays saved.

## The table

The series' page shows the **Standings**, with the race days as columns and the **Points**:

- **Places** count among those not disqualified: a disqualified entry gets no points and no bonus, and those behind move up.
- **Fastest lap**: the best lap of those not disqualified; on a tie, the better placed.
- **Pole**: the first of the day's qualifying, if they drove the race and were not disqualified.
- **Taking part**: every entry not disqualified.
- **Dropped results** are struck through. A race day missed is dropped first, then the fewest points, then the earlier race day. A competitor's results are never all dropped.

In the table, "–" marks a race day missed and "DSQ" a disqualification. After a race, the winner screen in the race views shows the new series standing.

![A driver series with its points scheme, the standings with a column per race day and the dropped results struck through, and the race days, four driven and two still to come.](../images/race-control/heats-series.png)

## Closing, printing and exporting

- **Close series** at the end of the season: a closed series takes no more changes and moves to **Closed** in the list. **Open again** reopens it.
- **Print / PDF**, **JSON** and **CSV** print and export the table. It prints light on white paper, also from the dark colour scheme, with the [logo for printouts](results-and-analysis.md#logo-for-printouts) at the top right; a theme does not print. The logo shows only on paper.
  - The JSON follows the schema `schemas/slotpilot.series.v1.schema.json` in SlotPilot's source.
  - In the CSV, a dropped result is in parentheses, "-" is a race day missed and "DSQ" a disqualification.
- **Certificates** prints certificates of the table, places 1–3 ticked at first (see [Records, statistics and certificates](records-statistics-certificates.md)).
- **Delete series** deletes the series; its results stay saved.

## Importing a result of another installation

A race day may be driven on another track with another SlotPilot. Bring its result in on the series' page:

1. On the other installation, export the result as **JSON** from its page under **Results**.
2. On the series' page, under **Import a result of another installation**, click **Choose a result file** and choose the file (at most 16 MiB, with at most 256 entries).
3. Check the drivers: **In the file** beside **Here**. Drivers are matched by their full name, ignoring case and extra spaces; choose another driver by hand, or **New driver**. If several drivers may be meant, here or in the file, nobody is chosen: pick who it is before you import.
4. Choose the **Race day** and click **Import**.

The imported result counts for the series and the statistics, not for the records. It shows as **imported**. If the file carries the name of its run, the imported result keeps it.
