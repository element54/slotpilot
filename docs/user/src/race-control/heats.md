# Races in heats

This page helps you race with more drivers than lanes in heats, from the format and the start order to the overall standings.

A race in heats lets more drivers race than the track has lanes. Each heat is a race of its own on the track, and overall standings over all heats decide the result.

1. Choose the [format](#formats) in the race profile.
2. [Choose the drivers and the start order](#choosing-the-drivers-and-the-start-order) on the **Race** page; SlotPilot makes [the heat plan](#the-heat-plan).
3. [Run the heats](#running-the-heats) one after the other and follow the [overall standings](#overall-standings).

## Formats

The race profile's **Heats** tab sets the format under **More drivers than lanes** (see [Race profiles](race-profiles.md)):

| Format | What happens |
|---|---|
| **One driver per lane** | No heats: an ordinary race. |
| **Everyone on every lane** | Every driver drives once on every lane. The result adds up all heats. **Lane changes** sets how drivers move from lane to lane: **in turn** or **alternating**. |
| **Heats and final** | Drivers drive heats in groups; the best of the heats drive a final, which decides their places. Its settings are below. |
| **Tournament bracket** | Duels in single elimination; see [Tournament brackets](brackets.md). |

**Heats and final** has these settings:

| Setting | Choices |
|---|---|
| **Groups** | **neighbours in the start order** or **spread out**. |
| **Heats** | **each group drives once**, or changes lanes **in turn** or **alternating**. |
| **Fewer finalists than lanes** | Limits the **Finalists**; without it, there is one finalist per lane. |
| **Final** | **one heat**, or changes lanes as the heats do. |

Each heat is a lap race or a time race as the race profile's **Race** tab says; race control may change its laps or duration in setup, for every heat alike (see [Changing the length](practice-qualifying-race.md#changing-the-length)). Once the first heat has started, the length stays until the race is over. For a time race ending with the metre lap, see [The metre lap in heats](#the-metre-lap-in-heats).

With **Heats and final**, the final can also be a knock-out race: switch on **Final as a knock-out race**. Then:

- the heats go by laps or time as set;
- the final is one heat;
- in it the last driver goes out at the end of each section (see [Knock-out races](race-formats.md#knock-out-races)).

> **Note:** In a time race in heats whose **Clock in a time race** **runs on** during a pause, the drivers of a heat with pauses lose laps against those who did not drive in it. So a new race profile lets the clock stop once you choose heats, until you set it yourself.

## Choosing the drivers and the start order

With a race profile with heats, everyone in the list **Drivers and cars** on the **Race** page takes part, however many lanes there are. It is the same list as for every other run (see [Choosing the drivers](practice-qualifying-race.md#choosing-the-drivers)), so drivers you put on the lanes for practice are in it already.

1. Below the list, choose a driver or a saved team under **Add a driver or team …**. Repeat for every driver, or click **Whole club** for all of them but guests. Somebody SlotPilot does not know you enter by [typing the name](drivers-cars-teams.md#typing-a-name).
2. Choose the **Car** at each driver's row.
3. Under **Start order**, at the top of the list, choose how the order is decided:
   - **drawn**: at random. Click **Draw again** for a new draw, also [from a race view](race-views.md#drawing-again-and-noting-positions).
   - **by hand**: move drivers with **Move up** and **Move down**.
   - **by qualifying**: by the last qualifying. Drivers not in it start last. Without a qualifying yet, or after the last one was discarded, the order of the list applies.
4. **Remove** takes a driver off the list, the bin below it everyone.

A saved team enters a race in heats like a driver: choose it from the teams in the list. See [Drivers, cars and teams](drivers-cars-teams.md).

![The Race page in setup of a race in heats: six drivers in the race, each with a car, the start order by hand, and below them the plan of two heats on three lanes.](../images/race-control/heats-setup.png)

## The heat plan

SlotPilot plans the heats from the drivers and the start order. In this order, it:

1. puts everyone once on every lane;
2. has as few drivers as possible drive twice in a row;
3. lets the same drivers meet as rarely as possible.

From twice as many drivers as lanes, nobody drives two heats in a row.

The plan, **Heats**, shows each heat with its drivers on their lanes and whether it is **running**, **next** or **driven**. Where it stands:

- In setup: below the drivers, over the whole width.
- Between heats: above the standings of the heat just driven.
- While a heat is under way, start lights and pauses included, and once the race is over: below the standings.

With [ready buttons](practice-qualifying-race.md#ready-to-start) at the track, the plan shows in setup and between heats who of the next heat is ready.

## Running the heats

1. Click **Start** for the first heat.
2. After each heat the state is **Between runs**. Click **Start heat 2**, and so on, to start the next one.

While a heat runs:

- **End heat 2** ends only this heat early, with a result: its drivers keep the laps they have. If it is the last heat of one of them and the race ends with the metre lap, it asks for the metre laps first, see [Ending a heat early](#ending-a-heat-early).
- **Discard heat 2** drops only this heat, without a result. The same heat is driven again next.
- **End whole race** ends the race: the heat under way keeps its result, and heats not driven yet count nothing.

The end of each heat is announced as "Heat … over", the end of the whole race with the overall winner.

![The Race page between two heats: the heat plan with the heat driven and the next one, below it the standings of the heat just driven, and beside them the overall standings and the list of penalties and corrections.](../images/race-control/heats-between.png)

Penalties and lap corrections go to the heat on show (see [Penalties in races in heats](penalties-and-corrections.md#penalties-in-races-in-heats)).

Between heats, race views keep the heat just driven until the start lights count down to the next one.

## The metre lap in heats

In a time race ending with the [metre lap](practice-qualifying-race.md#the-metre-lap), every driver drives one long distance over all their heats. When the time of a heat is up, the cars stay where they stopped:

1. Leave each car at its mark, or put it at the same mark on the lane of its driver's next heat. A driver who sits out a heat goes on from there later. If you like, [note where the cars stand](#noting-where-the-cars-stand).
2. In the next heat it starts from that mark. The first time it crosses the line, it completes the lap begun in the heat before. That lap counts, but its time does not: it is never a best lap (lists of laps mark it with "*"), and the driver gets no reaction time in this heat.
3. After a driver's last heat, enter the metre lap in the **Metre lap** box, or in the [dialog of a race view](race-views.md#entering-the-metre-lap-in-a-race-view). Only this one counts: the result is all laps plus that metre lap.

- A heat after which every driver has another one to come is over by itself 3 seconds after its time, once the cars have rolled out. A lap that a device reports later than that is lost.
- The **Metre lap** box asks for the drivers whose last heat this was. Drivers with more heats to come are below them, under **Start of the next heat: optional, does not count**.
- The power comes back on between the heats: hands off the controllers until the cars stand where they start.
- A car that did not cross the line in its first heat, because it stood before the line at the start, starts from there again.
- After discarding a heat, put the cars back where they stood before it.
- **Heats and final**: the heats are one distance, and the final is a new one. Everyone starts it at the line, and its own metre lap counts.
- **Tournament bracket**: each duel is one distance over its two runs, so the metre lap after the second run counts. The next round starts at the line.
- **End whole race** before all heats are driven asks for the metre laps still missing, see [Ending the race early](#ending-the-race-early).

> **Note:** Race profiles made before follow this rule too: earlier versions asked for the metre lap after every heat, added all of them up, and started every heat at the line. Saved results stay as they are.

### Noting where the cars stand

After a heat, the **Where the cars stand** box beside the standings has a field for every driver who drives on from where their car stopped, also for those who sit out the next heat. Enter the mark and click **Note positions**. In a race view, [**Note positions**](race-views.md#drawing-again-and-noting-positions) opens the same fields. In the last heat of some drivers, you can enter it for the others in the **Metre lap** box right away.

- The heat plan then says **Starts at 47** at the driver's next heat, and so does the [finish screen of the heat](#the-finish-screen-of-a-heat). Without an entry both say **Starts where the car stands**.
- It is optional and counts for nothing. An empty field changes nothing in the race.
- You can correct or clear it until the driver's next heat starts.
- After a heat is discarded, the positions from before it apply again.

### Ending a heat early

Ending a heat, e.g. with **End heat 2**, before its time is up works as if its time had run out at that moment, if it is the last heat of at least one of its drivers:

1. The power goes off, and "Time is up" is announced. A car that crosses the line within 3 seconds still gets that lap, unless the heat was paused.
2. Enter the metre laps of the drivers whose last heat it was and, if you like, where the other cars stand. Only then is the heat over, or with the last heat the race.

If every driver in it has another heat to come, the heat is over at once, and the cars go on from where they stopped.

### Ending the race early

If you click **End whole race** before every driver has a metre lap, a dialog asks for the missing ones, so that everyone is ranked alike:

1. While a heat is still under way, pause it first, so that the cars stand still.
2. Enter for each driver how far their car got on the last lap they drove. The position you noted last is filled in; **Outdated: has driven on since** marks one from before the driver's latest heat. An empty field counts 0.
3. Click **End whole race**. The race is over, the heats not driven yet are left out, and the metre laps cannot be changed afterwards. **Cancel** or Esc goes back to the race.

In a tournament bracket it asks only for the drivers of duels in their second run, as no other duel can be decided.

## The finish screen of a heat

After each heat but the last, every race view shows the heat's finish screen until the next heat starts:

- the heat's result on a podium;
- who drives next, with fuel or tire wear also the tank and tires each driver starts with, and with the [metre lap](#the-metre-lap-in-heats) the mark their car starts at;
- the standings so far.

Each display can switch it off with its winner screen. See [The winner screen](race-views.md#the-winner-screen).

## Overall standings

**Overall standings** beside the standings of the heat on the **Race** page list every driver with the heats driven, the laps, the time and the best lap.

- **Places**: by laps over all heats, then by the time: the sum of the race clock at each driver's last lap of every heat. A driver with laps of a heat added by hand comes after those with as many laps driven.
- **Final**: once the final is seeded, the finalists come first, in the order of the final; everyone else follows in the order of the heats.
- **Rounds**: with a final or a bracket, click a round below the overall standings to see its standings.
- **Consistency race**: the standings add the **Spread** and place by it, over the heats driven (the final alone for finalists).

## Fuel and tires between heats

With fuel or tire wear, each driver takes their tank and tires to their next heat, unless the race profile says otherwise. The final starts with full tanks and new tires. See [Fuel between heats](fuel-and-pit-stops.md#fuel-between-heats).

Between heats, the heat plan and the finish screen show the tank and tires each driver of the next heat starts with: for the final a full tank and new slicks.

## Results of a race in heats

SlotPilot saves each heat as a result of its own and, at the end, the overall result. A heat result also keeps the standings right after it. See [Results and analysis](results-and-analysis.md), and for later penalties [After the run: saved results](penalties-and-corrections.md#after-the-run-saved-results).
