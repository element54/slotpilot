# Race formats

This page explains the race formats beyond a plain lap or time race: knock-out races and consistency races. For more drivers than lanes, see [Races in heats](heats.md) and [Tournament brackets](brackets.md).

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
