# Race series

This page helps you count races over a season in a race series: its points scheme, its rounds and its table.

A race series counts the results of several races, the rounds, by a points scheme and shows a table.

Series are on the **Series** page (**Public** → **Competitions** → **Series**). Everyone can see them; race control makes and changes them. Click a series in the list to open its page.

1. [Make a series](#making-a-series) with its points scheme.
2. [Plan its rounds](#planning-rounds), if you like.
3. [Assign the results](#assigning-results) of races to it, and read [the table](#the-table).
4. At the end of the season, [close, print and export](#closing-printing-and-exporting) it.

## Making a series

1. Open **Public** → **Competitions** → **Series** and click **New series**.
2. Enter the **Name** and choose the **Kind**:
   - **Driver series**: takes races without teams.
   - **Team series**: takes only races of saved teams, whose drivers may change from round to round.
3. Under **Points scheme**, choose a template under **Start from**, then change it if you like:
   - **Points by place**: points of the places from the first on, separated by commas. Places beyond get none.
   - **Linear**: the first gets as many points as entries started, each next one less.
   - **Bonus for the fastest lap**, **Bonus for the pole** and **Bonus for taking part**: 0 for none.
4. Set **Dropped results**: how many of each competitor's worst results do not count.
5. Choose what decides **On equal points**:
   - **More wins, second places, …, then the last round both drove**;
   - **The better place in the last round both drove**;
   - **Share the place**.
6. Click **Save**.

The templates that come with SlotPilot are:

- **Grand prix (25-18-15-12-10-8-6-4-2-1)**;
- **Linear (first gets as many as started)**;
- **Club (10-8-6-5-4-3-2-1)**.

Click **Save as template** to keep a scheme of your own for later series.

> **Note:** A series keeps its own copy of the points, so changing or deleting a template changes no series.

## Planning rounds

You need not plan rounds ahead: a result assigned to a series without a free round gets a new round, dated the day of the run.

To plan one:

1. On the series' page, go to **Plan a round**.
2. Enter the **Name of the round**, the **Date** and the **Track** (or **Any track**).
3. Click **Plan a round**.

The **Calendar** lists the rounds with their race and qualifying results. A round without a name shows as "Round 1", "Round 2" and so on.

## Assigning results

Each round counts one race and may count one qualifying for the pole bonus. A race in heats counts with its overall result. Practice and mini races never count.

- **Before the race**: in setup, choose the **Series** and the **Round** (**Next open one** by default). Every race, race in heats and qualifying saved then goes to that round. After a race, the choice moves on to the next open round.
- **Afterwards**: on the result's page under **Results**, choose the series under **Assign to series** and click **Assign** (see [Results and analysis](results-and-analysis.md)).
- **In a race evening**: the final race and its qualifying go to the series chosen in setup (see [Race evenings and tournaments](race-evenings.md)).

**Take out of the series** in the calendar removes a result from its round; the result stays saved.

## The table

The series' page shows the **Standings**, with the rounds as columns and the **Points**:

- **Places** count among those not disqualified: a disqualified entry gets no points and no bonus, and those behind move up.
- **Fastest lap**: the best lap of those not disqualified; on a tie, the better placed.
- **Pole**: the first of the round's qualifying, if they drove the race and were not disqualified.
- **Taking part**: every entry not disqualified.
- **Dropped results** are struck through. A round missed is dropped first, then the fewest points, then the earlier round. A competitor's results are never all dropped.

In the table, "–" marks a round missed and "DSQ" a disqualification. After a race, the winner screen in the race views shows the new series standing.

![A driver series with its points scheme, the standings with a column per round and the dropped results struck through, and the calendar with four rounds driven and two still open.](../images/race-control/heats-series.png)

## Closing, printing and exporting

- **Close series** at the end of the season: a closed series takes no more changes and moves to **Closed** in the list. **Open again** reopens it.
- **Print / PDF**, **JSON** and **CSV** print and export the table. It prints light on white paper, also from the dark colour scheme, with the [logo for printouts](results-and-analysis.md#logo-for-printouts) at the top right; a theme does not print. The logo shows only on paper.
  - The JSON follows the schema `schemas/slotpilot.series.v1.schema.json` in SlotPilot's source.
  - In the CSV, a dropped result is in parentheses, "-" is a round missed and "DSQ" a disqualification.
- **Certificates** prints certificates of the table, places 1–3 ticked at first (see [Records, statistics and certificates](records-statistics-certificates.md)).
- **Delete series** deletes the series; its results stay saved.

## Importing a result of another installation

A round may be driven on another track with another SlotPilot. Bring its result in on the series' page:

1. On the other installation, export the result as **JSON** from its page under **Results**.
2. On the series' page, under **Import a result of another installation**, click **Choose a result file** and choose the file (at most 16 MiB, with at most 256 entries).
3. Check the drivers: **In the file** beside **Here**. Drivers are matched by their full name, ignoring case and extra spaces; choose another driver by hand, or **New driver**. If several drivers may be meant, here or in the file, nobody is chosen: pick who it is before you import.
4. Choose the **Round** and click **Import**.

The imported result counts for the series and the statistics, not for the records. It shows as **imported**. If the file carries the name of its run, the imported result keeps it.
