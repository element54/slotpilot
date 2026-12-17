# Heats and series

This page helps you race with more drivers than lanes, in heats or as a tournament bracket, and count races over a season in a race series.

## Races in heats

A race in heats lets more drivers race than the track has lanes. Each heat is a race of its own on the track, and overall standings over all heats decide the result.

### Formats

The race profile's **Heats** tab sets the format under **More drivers than lanes** (see [Race profiles](race-profiles.md)):

| Format | What happens |
|---|---|
| **One driver per lane** | No heats: an ordinary race. |
| **Everyone on every lane** | Every driver drives once on every lane. The result adds up all heats. **Lane changes** sets how drivers move from lane to lane: **in turn** or **alternating**. |
| **Heats and final** | Drivers drive heats in groups; the best of the heats drive a final, which decides their places. **Groups** are **neighbours in the start order** or **spread out**. Under **Heats**, each group drives once (**each group drives once**) or changes lanes **in turn** or **alternating**. **Fewer finalists than lanes** limits the **Finalists**; without it, there is one finalist per lane. The **Final** is **one heat** or changes lanes as the heats do. |
| **Tournament bracket** | Duels in single elimination; see [Tournament brackets](#tournament-brackets). |

Each heat is a lap race or a time race as the race profile's **Race** tab says. With **Heats and final**, the final can also be a knock-out race: switch on **Final as a knock-out race**. The heats then go by laps or time as set, the final is one heat, and in it the last driver goes out at the end of each section (see [Knock-out races](practice-qualifying-race.md#knock-out-races)).

> **Note:** In a time race in heats whose **Clock in a time race** **runs on** during a pause, the drivers of a heat with pauses lose laps against those who did not drive in it. So a new race profile lets the clock stop once you choose heats, until you set it yourself.

### Choosing the drivers and the start order

When the race profile has heats, the **Race** page shows **Drivers in the race** in place of the lane table.

1. In the empty row at the end of the list, choose a driver or a saved team, and a car.
2. Click **Add**. Repeat for every driver.
3. Under **Start order**, choose how the order is decided:
   - **drawn**: at random. Click **Draw again** for a new draw.
   - **by hand**: move drivers with **Move up** and **Move down**.
   - **by qualifying**: by the last qualifying. Drivers not in it start last. Without a qualifying yet, the order of the list applies.
4. **Remove** takes a driver out of the race.

A saved team enters a race in heats like a driver: choose it from the teams in the list. See [Drivers, cars and teams](drivers-cars-teams.md).

![The race page in setup of a race in heats: six drivers in the race, each with a car, the start order by hand and the plan of two heats on three lanes.](../images/race-control/heats-setup.png)

### The heat plan

SlotPilot plans the heats from the drivers and the start order. It puts everyone once on every lane, then has as few drivers as possible drive twice in a row, then lets the same drivers meet as rarely as possible. From twice as many drivers as lanes, nobody drives two heats in a row.

The plan, **Heats**, shows each heat with its drivers on their lanes and whether it is **running**, **next** or **driven**. In setup and between heats it stands above the standings, below the drivers in setup, so adding drivers does not push their list down. While a heat is under way, start lights and pauses included, it moves below the standings.

### Running the heats

1. Click **Start** for the first heat.
2. After each heat the state is **Between runs**. Click **Next heat** to start the next one.

While a heat runs:

- **End heat** ends it early with a result: its drivers keep the laps they have.
- **Discard heat** drops it without a result. The same heat is driven again next.
- **End with result** ends the whole race: the heat under way keeps its result, and heats not driven yet count nothing.

Penalties and lap corrections go to the heat on show (see [Penalties in races in heats](penalties-and-corrections.md#penalties-in-races-in-heats)). Between heats, race views keep the heat just driven until the start lights count down to the next one.

The end of each heat is announced as "Heat … over", the end of the whole race with the overall winner.

### The finish screen of a heat

After each heat but the last, every race view shows the heat's finish screen until the next heat starts: the heat's result on a podium, who drives next, and the standings so far. Each display can switch it off with its winner screen. See [Race views, presets and announcements](race-views.md).

### Overall standings

**Overall standings** below the **Race** page's table list every driver with the heats driven, the laps, the time and the best lap.

- **Places**: by laps over all heats, then by the time: the sum of the race clock at each driver's last lap of every heat. A driver whose laps of a heat were all set by hand comes after those with as many laps driven.
- **Final**: once the final is seeded, the finalists come first, in the order of the final; everyone else follows in the order of the heats.
- **Consistency race**: the standings add a **Spread** column and place by it, over the heats driven (the final alone for finalists).

### Fuel and tires between heats

With fuel or tire wear, each driver takes their tank and tires to their next heat, unless the race profile says otherwise; the final starts with full tanks and new tires. See [Fuel between heats](fuel-and-pit-stops.md#fuel-between-heats).

Between heats, the heat plan and the finish screen show the tank each driver of the next heat starts with.

### Results of a race in heats

SlotPilot saves each heat as a result of its own and, at the end, the overall result. A heat result also keeps the standings right after it. See [Results and analysis](results-and-analysis.md), and for later penalties [After the run: saved results](penalties-and-corrections.md#after-the-run-saved-results).

## Tournament brackets

A tournament bracket is a race with more drivers than lanes, run as duels in single elimination up to the final. Choose **Tournament bracket** as the format under **More drivers than lanes** in the race profile.

- **Seeding**: by the start order, the first against the last, with byes for the best seeds when the field is not a power of two. Change it with a new draw or by hand, or start by qualifying.
- **Duels**: each duel is driven twice, with the lanes swapped. The laps of both runs add up.
- **Lanes**: on more than two lanes, duels run side by side on pairs of lanes. With an odd number of lanes the last lane stays unused, without power where it has a relay of its own.
- **Winner of a duel**: more laps win. Then laps of a run all set by hand lose. Then the shorter sum of the times to each driver's last lap wins, then the better seed. A disqualified driver loses.
- **Third place**: the losers of the semi-finals drive for third place, before the final.
- **Places**: drivers out in the same round share their places (5–8, for example).
- **Fuel and tires** go only from the first run of a duel to the second. Penalties and teams work as in heats.

The **Race** page shows the bracket beside the heat plan; in setup, its help button explains the seeding. The race views show the bracket between duels, and there is a race view design of its own for it. The winners of a round are fixed once the next round is planned, so a later penalty changes no pairing. The result keeps the bracket.

![The tournament bracket of six drivers during the quarter-finals: two seeds through without a race, two duels running side by side with their laps and times, the semi-finals, the final and the match for third place still to be decided.](../images/race-control/heats-bracket.png)

## Race series

A race series counts the results of several races, the rounds, by a points scheme and shows a table. Series are on the **Series** page (**Public** → **Series**). Everyone can see them; race control makes and changes them.

### Making a series

1. Open **Public** → **Series** and click **New series**.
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

The built-in templates are **Formula 1 (25-18-15-12-10-8-6-4-2-1)**, **Linear (first gets as many as started)** and **Club (10-8-6-5-4-3-2-1)**. Click **Save as template** to keep a scheme of your own for later series. A series keeps its own copy of the points, so changing or deleting a template changes no series.

### Planning rounds

On the series' page, under **Plan a round**, enter the **Name of the round**, the **Date** and the **Track** (or **Any track**), and click **Plan a round**. The **Calendar** lists the rounds with their race and qualifying results. A round without a name shows as "Round 1", "Round 2" and so on.

You need not plan rounds ahead: a result assigned to a series without a free round gets a new round, dated the day of the run.

### Assigning results

Each round counts one race and may count one qualifying for the pole bonus. A race in heats counts with its overall result. Practice and mini races never count.

- **Before the race**: in setup, choose the **Series** and the **Round** (**Next open round** by default). Every race, race in heats and qualifying saved then goes to that round. After a race, the choice moves on to the next open round.
- **Afterwards**: on the result's page under **Results**, choose the series under **Assign to series** and click **Assign** (see [Results and analysis](results-and-analysis.md)).
- **In a race evening**: the final race and its qualifying go to the series chosen in setup (see [Race evenings and tournaments](race-evenings.md)).

**Take out of the series** in the calendar removes a result from its round; the result stays saved.

### The table

The series' page shows the **Standings**, with the rounds as columns and the **Points**:

- **Places** count among those not disqualified: a disqualified entry gets no points and no bonus, and those behind move up.
- **Fastest lap**: the best lap of those not disqualified; on a tie, the better placed.
- **Pole**: the first of the round's qualifying, if they drove the race and were not disqualified.
- **Taking part**: every entry not disqualified.
- **Dropped results** are struck through. A round missed is dropped first, then the fewest points, then the earlier round. A competitor's results are never all dropped.

In the table, "–" marks a round missed and "DSQ" a disqualification. After a race, the winner screen in the race views shows the new series standing.

![A driver series with its points scheme, the standings with a column per round and the dropped results struck through, and the calendar with four rounds driven and two still open.](../images/race-control/heats-series.png)

### Closing, printing and exporting

- **Close series** at the end of the season: a closed series takes no more changes and moves to **Closed** in the list. **Open again** reopens it.
- **Print / PDF**, **JSON** and **CSV** print and export the table. The JSON follows the schema `schemas/slotpilot.series.v1.schema.json` in SlotPilot's source. In the CSV, a dropped result is in parentheses, "-" is a round missed and "DSQ" a disqualification.
- **Certificates** prints certificates of the table, places 1–3 ticked at first (see [Records, statistics and certificates](records-statistics-certificates.md)).
- **Delete series** deletes the series; its results stay saved.

### Importing a result of another installation

A round may be driven on another track with another SlotPilot. Bring its result in on the series' page:

1. On the other installation, export the result as **JSON** from its page under **Results**.
2. On the series' page, under **Import a result of another installation**, click **Choose a result file** and choose the file (at most 16 MiB).
3. Check the drivers: **In the file** beside **Here**. Drivers are matched by their full name, ignoring case and extra spaces; choose another driver by hand, or **New driver**.
4. Choose the **Round** and click **Import**.

The imported result counts for the series and the statistics, not for the records. It shows as **imported**.
