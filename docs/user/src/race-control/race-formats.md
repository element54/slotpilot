# Race formats

This page explains the race formats beyond a plain lap or time race: knock-out races, consistency races and the pursuit start. For more drivers than lanes, see [Races in heats](heats.md) and [Tournament brackets](brackets.md).

## Knock-out races

In a knock-out race, the driver with the fewest laps goes out at the end of each section, until one is left.

To set one up, in the race profile:

1. Choose **Knock-out race** as the **Race type**.
2. Set **One knock-out**: **every x laps of the leader** (5 by default) or **every x minutes** (2 by default, pauses not counted).

How it goes:

- **Who goes out**: whoever is last by laps. Laps taken off count. On equal laps, whoever completed their last lap later goes out.
- **Warning**: the driver in danger is warned 1 lap or 30 s before the end of the section ("Danger: …"), and every race view marks them. Set 0 for no warning.
- **Out**: "Knocked out: …" is announced. Their passes no longer count, and their lane loses its power at once where it has a relay of its own, and on a relay shared with other lanes once none of them drives any more ([A relay for several lanes](track-profiles.md#a-relay-for-several-lanes)); elsewhere the driver stops by themselves.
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

In a pursuit race every lane gets its green at a time of its own, worked out from the best laps of the qualifying before the race, and whoever completes the laps first wins.

To set one up, in the race profile on the **Race** tab:

1. Choose **Lap race** as the **Race type**, with the ranking by distance, and **One driver per lane** on the **Heats** tab.
2. Switch on **Pursuit start**.
3. Choose the **Order**:
   - **Pursuit – fastest first**: the driver with the best qualifying lap starts first, every other driver later by (own best lap − best lap of all) × laps of the race.
   - **Handicap – slowest first**: the driver with the slowest best lap starts first, every other driver later by (slowest best lap − own best lap) × laps of the race, so that everyone arrives at about the same time.
4. Set the **Largest gap (s)**: no driver starts more than this after the first (30 s by default, at most 300 s).

A driver without a qualifying time counts as the slowest. Without any qualifying time everyone starts together.

### Racing it

1. Drive a qualifying with the drivers of the race. SlotPilot keeps each driver's best lap, also across a restart of the service, until the next qualifying.
2. Choose the race. Below the drivers and cars, the **Race** page lists the **Start gaps** in the order the lanes start: each lane's driver, their **Qualifying best** ("No time" without one) and their **Start gap**, "With the first green" or e.g. "+4.200". The gaps follow your changes to the drivers on the lanes. If no driver of the race has a qualifying time, the page says "No qualifying: everyone starts together." instead.
3. Click **Start**. Without a qualifying the race starts all the same.
4. The start lights count down as for any race, in the race profile's start mode, and the first lane (or every lane with the same gap) starts with them. The lamps at the track show only this first start.
5. Every other lane gets its own green after its gap. Until then:
   - the race views count down at the lane, e.g. "Start in 3.2", where they mark a driver at the finish; so does the **Race** page under the lane's name in the standings;
   - displays with **Start light tones** beep at 3, 2 and 1 s before it (see [Race views](race-views.md#start-lights-on-the-displays)).

   At its green the start beep sounds and "Lane 2 go: …" is announced; with a track power relay per lane, the lane gets power only then.

- A car that passes start/finish before the start lights go out makes a false start as in any race (see [Start lights and false starts](start-lights.md#false-starts)).
- A car that passes start/finish after the first green but before its own makes a false start too: it is announced, the race goes on, and the race profile's penalty for a false start applies (once per driver, not again if they had one from the countdown). That pass does not count; the lap times of the lane count from its own green.
- A pause or chaos holds every green still to come. After the resume (in the race profile's start mode for resuming), each lane still waiting gets its green after the time it had left.
- The race clock runs from the first green, so the driver who completes the laps first wins. Lap times, best laps and records hold no gap.
- The result shows each driver's **Start gap** (see [A result](results-and-analysis.md#a-result)): how long after the first green they started, pauses not counted. The results CSV has it as `start_gap_s`. The event log lists each lane's green.

**Pursuit start** is not offered for a time race, a knock-out race, a consistency race, races in heats or a tournament bracket, nor in a mini race.
