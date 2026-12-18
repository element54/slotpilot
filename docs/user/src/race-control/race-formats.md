# Race formats

This page explains the race formats beyond a plain lap or time race: knock-out races, consistency races and the pursuit start. For more drivers than lanes, see [Races in heats](heats.md) and [Tournament brackets](brackets.md).

## Knock-out races

In a knock-out race, the driver with the fewest laps goes out at the end of each section, until one is left.

To set one up, in the race profile:

1. Choose **Knock-out race** as the **Race type**.
2. Set **One knock-out**: **every x laps of the leader** (5 by default) or **every x minutes** (2 by default, pauses not counted).

How it goes:

- **Who goes out**: whoever is last by laps. Laps taken off count. On equal laps, whoever completed their last lap later goes out.
- **Warning**: the driver in danger is warned 1 lap or 30 seconds before the end of the section ("Danger: …"), and every race view marks them. Set 0 for no warning.
- **Out**: "Knocked out: …" is announced. Their passes no longer count, and their lane loses its power at once where it has a relay of its own; elsewhere the driver stops by themselves.
- **The end**: the last driver left wins. The others are placed in the reverse order of going out; a disqualified driver comes last. The result shows the lap and time each driver went out.

Fuel, pit stops, penalties and teams work as in any race.

The **Race** page shows the section and how long until the next knock-out.

A race in heats can have a knock-out final (see [Races in heats](heats.md#formats)).

> **Note:** A knock-out due during a pause comes when you resume.

## Consistency races

In a consistency race the most even laps win, not the most laps. Choose **Consistency race: the most even laps win** under **Ranking** in the race profile.

How it goes:

- Drivers are placed by the smallest spread (the standard deviation) of their lap times, leaving out the first lap.
- A driver is rated from 5 laps. Drivers with fewer laps come after all rated ones, by laps. On a tie, more laps win.
- Time penalties add to the spread. Laps deducted and disqualification work as usual.
- The **Race** page and the race views show each driver's spread, and how far the last lap was off the driver's own mean, in place of the gap.

It works for races in heats too, over all heats.

## Pursuit start

In a pursuit race every lane is to get its green at a time of its own, worked out from the best laps of the qualifying before the race, and whoever completes the laps first wins.

> **Note:** So far only the race profile has this setting. The race itself does not start in pursuit yet: under such a profile everyone starts together, as in any lap race.

To set one up, in the race profile on the **Race** tab:

1. Choose **Lap race** as the **Race type**, with the ranking by distance, and **One driver per lane** on the **Heats** tab.
2. Switch on **Pursuit start**.
3. Choose the **Order**:
   - **Pursuit – fastest first**: the driver with the best qualifying lap starts first, every other driver later by (own best lap − best lap of all) × laps of the race.
   - **Handicap – slowest first**: the driver with the slowest best lap starts first, every other driver later by (slowest best lap − own best lap) × laps of the race, so that everyone arrives at about the same time.
4. Set the **Largest gap (s)**: no driver starts more than this after the first (30 seconds by default, at most 300).

A driver without a qualifying time counts as the slowest. Without any qualifying time everyone starts together.

**Pursuit start** is not offered for a time race, a knock-out race, a consistency race, races in heats or a tournament bracket, nor in a mini race.
