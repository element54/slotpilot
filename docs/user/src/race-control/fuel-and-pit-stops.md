# Fuel and pit stops

This page explains fuel, refuelling, pit stops, tire wear and rain: what you set in the race profile, what drivers must do at the track and what race control and the race views show.

- [Where cars refuel](#where-cars-refuel), [fuel](#fuel) and [pit stops](#pit-stops)
- [Tires](#tires), [rain](#rain) and [consumption by driving style](#consumption-by-driving-style)
- [Driver changes at a pit stop](#driver-changes-at-a-pit-stop) and [in the results](#in-the-results)

On a Carrera Digital Control Unit, its fuel switch decides whether the Control Unit or the race profile keeps the fuel, and its pit lane is where cars stop: see [Carrera Digital Control Unit](../operations/hardware/carrera-control-unit.md#fuel).

Which runs can have what:

- **Races and practice**: fuel, tires and rain. Pit stop limits are for races only. In a practice whose drivers [take turns](practice-qualifying-race.md#taking-turns-in-practice), each driver put on a lane starts with a full tank and new tires.
- **Mini races**: fuel, but no tires, rain, driving style or pit stop limits (see [Mini races](practice-qualifying-race.md#mini-races)).
- **Qualifying**: none of them.
- Pit stops count in every run.

## Where cars refuel

Each lane's refuel point is set in the track profile under **Refuelling** (see [Track profiles](track-profiles.md)):

- **Over the start/finish sensor**: the car stands on the start/finish sensor.
- **Over a refuel sensor of its own**: the car stands on a sensor in the pit lane.
- **In a refuel zone (entry and exit sensor)**: the car drives into a zone between two sensors and stands there. The start/finish sensor may be one of the two (see [One input for several things](track-profiles.md#one-input-for-several-things)).
- **Not at all**: the lane cannot refuel. The race views do not ask its driver to.

The refuel point is where everything at the pit happens:

- Cars refuel and change tires there.
- Pit stops count there.
- A stop and go is served there, or on start/finish where the lane has no refuel point apart from it.

> **Note:** On a track without any refuel point, SlotPilot leaves tires and rain out.

## Fuel

Fuel is on in new race profiles. Each lap uses a share of a full tank. When the tank runs low, the driver must stop at the refuel point and stand there while fuel flows in.

### Settings

The race profile's **Fuel, tires & pits** tab has a column **Fuel**; its heading switches fuel on and off (see [Race profiles](race-profiles.md)):

| Setting | What it does | Default |
|---|---|---|
| **Use per lap (%)** | The fuel a lap uses, in percent of a full tank. | 2.5 |
| **Reminders at (%)** | Tank levels at which the driver is reminded to refuel, once each; again after refuelling. Without levels there are no reminders. | 20, 10, 5 |
| **Warning level** | From this level (**“low” from**) the displays show the tank as low. | 20 |
| **At the pit** | How the car refuels: **Fill while standing** (this many percent a second while the car stands), **Fixed amount** (this amount once per stop) or **Fill up** (a full tank once per stop). Fuel flows only once the car has stood as long as set at **after**. | **Fill while standing**, 15 % a second, after 2 s |
| **When empty / worn** | What laps on an empty tank do: **Laps do not count**, or **Penalty per lap** in seconds. | **Laps do not count** |
| **Take to the next heat** | In a race in heats, each driver takes what is left in the tank to their next heat. | on |
| **By driving style** | Fast laps cost more fuel, slow ones less; see [Consumption by driving style](#consumption-by-driving-style). | off |

### During a run

- **Fuel column**: the **Race** page shows each car's tank as a bar, with **refuelling** while fuel flows in and **empty** when the tank is dry. The race views show it too.
- **Reminders**: at each reminder level the driver is told, e.g. "Anna: fuel at 10 %".
- **Empty tank**: "Anna: out of fuel" is announced at every lap until the car has refuelled. Those laps do not count or cost the penalty, as the race profile says.
- **No more fuel**: a tank takes no more fuel once its driver has finished, is disqualified or knocked out, has made the most pit stops allowed, or the race is over.

With the simulator, hold the keys that keep a car at its refuel point (see [Drive the simulator](../getting-started/first-race.md#drive-the-simulator)).

### Fuel between heats

In a race in heats, each driver starts a heat with what was left in their tank at the end of their last heat. Nobody refuels between heats.

- The final always starts with full tanks.
- A discarded heat starts again with the same fuel.
- A tank low or empty at the start is announced after the first lap.
- Switch **Take to the next heat** off, and every heat starts with full tanks.

Tires go to the next heat in the same way (see [Tires](#tires)).

## Pit stops

Every stop at the refuel point that lasts long enough is a pit stop, in every run. Driving through never counts. A pause ends a stand.

A pit stop is announced with how long the car stood, e.g. "Pit stop Anna: … s", and the standings of the **Race** page and the race views count them, e.g. "2× pit".

In races, the race profile can also limit them, per heat in a race in heats:

| Setting | What it does | Default |
|---|---|---|
| **Counts from a stand of** | The shortest stand in seconds that counts as a pit stop. | 1 |
| **Most pit stops** | **At most** this many stops. **After that**: **no more fuel** once the last stop allowed is over, or a penalty for each stop beyond. | off; 3 stops, then **no more fuel** |
| **Required pit stops** | **At least** this many stops. A driver who is done (finished, or the race or heat over) with stops missing gets the **Penalty per missing stop** once for each. | off; 1 stop, 10 s time penalty |

While stops are required, the standings show what is still open, e.g. "1× pit, 1 required open", and a tick once they are made ("2× pit ✓"). Penalties for pit stops show as **automatic: pit stops** (see [Penalties and corrections](penalties-and-corrections.md)).

## Tires

Tires wear lap by lap. A car that stands at its refuel point for the change time gets new tires of the type for the weather. Without tire wear, only tires of the wrong type are changed (see [Tires in the rain](#tires-in-the-rain)).

Tire wear is off unless the race profile switches it on: the heading of the **Tires** column in the **Fuel, tires & pits** tab. With [rain](#rain) on, every car has slicks or rain tires also without tire wear.

| Setting | What it does | Default |
|---|---|---|
| **Use per lap (%)** | How much of new tires a lap wears off; with rain on also how many times faster rain tires wear on a dry track (**rain tires when dry**). | 2; 3 times |
| **Reminders at (%)** | Tire levels at which the driver is reminded to change tires, once each; again after a change. | 30, 20, 10 |
| **Warning level** | Below this level (**“worn” below**) the tires are worn. | 20 |
| **At the pit** | How long the car must stand for a change (**Change takes**). With rain on, the change time is in the **Rain** tab. | 5 s |
| **When empty / worn** | What laps on worn tires do: **Rising penalty per lap** (from the penalty at the worn level up to the penalty at 0 %), **Laps do not count**, or **Fixed penalty per lap**. | **Rising penalty per lap**, 0.2 s up to 1 s |
| **Take to the next heat** | In a race in heats, each driver takes their tires to their next heat. Every heat starts dry, so rain tires become slicks, worn as they were. The final always starts on new tires. | on |
| **By driving style** | Fast laps wear more, slow ones less. | off |

- **Changing**: the tires are changed once per stop, while refuelling goes on, and the stop counts as a pit stop. A pause starts the stand again. A stop beyond the most pit stops allowed gets no change.
- **Shown**: the **Race** page, in one column with the tank, and most race views show the tires as a bar with their type, a sun for **Slicks** or a rain cloud for **Rain tires**, and **worn** or **changing**. The sports gauges, the chronograph and the vintage board show only the type, while the race has rain (see [Rain](#rain)); the chaos view shows no tires.
- **Announced**: "Tires Anna: 20 %" at each reminder, "Anna: tires worn", and "Anna: tires changed, slicks" or "…, rain tires".

## Rain

Rain falls on the whole track. Every run and every heat starts dry.

Rain is off unless the race profile switches it on in its **Rain** tab (**Races and practice with rain**).

| Setting | What it does | Default |
|---|---|---|
| **Warning before rain begins or ends (s)** | How long before a change of weather it is announced. With 0 it is not announced: the weather changes at once. | 30 |
| **Rain also at random** | Rain also comes by itself, not only when race control calls it. | on |
| **Average dry time (min)** | How long it stays dry on average, from the start or the end of a shower until it rains. | 20 |
| **Shortest dry time (min)** | How long it stays dry at least after a shower. | 1 |
| **Average length of a shower (min)** | How long it rains on average. | 3 |
| **Shortest shower (min)** | How long it rains at least. | 1 |
| **Change time (s)** | How long a car must stand at its refuel point for a change of tires, with and without tire wear. | 5 |
| **Penalty per lap on the wrong tires (s)** | Laps on slicks in the rain or rain tires on a dry track, with and without tire wear. | 1 |

The last two are under **Tires in the rain**. How fast rain tires wear on a dry track is set with tire wear, in the **Fuel, tires & pits** tab.

### Rain at random

Nobody can tell when it will rain: SlotPilot draws anew how long each dry time and each shower lasts. Many are shorter than the average, a few much longer, so a race may stay dry or have several showers.

- At the start of a run or heat the shortest dry time does not count: it may rain as soon as the warning time is over.
- No dry time and no shower is shorter than the warning, so you are always warned in time.
- The averages must not be below the shortest times and the warning. An average as long as the shortest time makes every dry time or shower the same length.
- Rain you call yourself lasts until you end it. After that it rains at random again.

Below the settings, a small table shows the **Chance of rain**: how likely it rains at least once in a race of 5, 10, 15 and 30 minutes and, in a time race, of the race profile's own length. It follows as you type. With the defaults that is:

| Length of the race | Chance of rain |
|---|---|
| 5 min | 21 % |
| 10 min | 39 % |
| 15 min | 52 % |
| 30 min | 78 % |

In a race in heats it is the chance of each heat, as every heat starts dry.

### Tires in the rain

With rain on, every car has a tire type, also without tire wear:

- Every run and every heat starts on slicks. A car that stands at its refuel point for the change time gets the tires for the weather: rain tires while it rains, slicks while it is dry. The change works as with tire wear (see [Tires](#tires)), and the stop counts as a pit stop.
- Without tire wear, a stop changes the tires only if they are the wrong type for the weather. A stop just for fuel keeps them, and nothing is announced. If rain begins or ends while the car stands, the change time counts from that moment.
- With tire wear, every stop of at least the change time gives new tires.
- Every lap on the wrong tires for the weather costs the penalty: slicks in the rain, rain tires on a dry track.
- Without tire wear the tires never wear: no bar, no reminders, never worn. The **Race** page, the heat plan, the heat's finish screen and the race views show a sun for slicks and a rain cloud for rain tires beside each driver, also while it is dry; the chaos view shows none.
- Tires on the wrong type for the weather show their symbol in red, blinking as long as they stay wrong (only red where the computer asks for less motion).
- Tire changes are announced ("Anna: tires changed, rain tires"), and results keep the changes, the penalties and the laps on the wrong tires as with tire wear.

> **Note:** A race profile of SlotPilot 0.2.0 with rain and without tire wear now races with tire types and the penalty of 1 s per lap on the wrong tires. Set the penalty to 0 in the **Rain** tab to race without it. A run begun before the update goes on as it began, without tires.

To call the weather yourself while a race or practice runs or is paused:

1. Click **Rain** in the command bar.
2. While it rains or rain is coming, the button is **Dry**: click it to end the rain. Clicking **Dry** while rain is still coming calls the rain off.

The change comes after the warning time and lasts until you call it off.

What everyone sees and hears:

- **Shown**: the **Race** page and the race views show the weather on top, once for all lanes (**Driver cockpit: columns** in its bar below): **Rain**, "Rain in 30 s" or "Dry in 30 s". Many race view designs show rain falling.
- **Announced**: rain is announced as it comes ("Rain in 30 seconds", "Rain: the track is wet") and goes ("Rain ends in 30 seconds", "Rain over: the track is dry").

See [Race views and presets](race-views.md) and [Announcements and tones](announcements.md).

![The Race page while it rains: Rain beside the race clock, the Dry button in the command bar, and a bar for the fuel and one for the tires at each lane, with time penalties for laps on slicks.](../images/race-control/fuel-rain.png)

## Consumption by driving style

With driving style on, fast laps use more fuel and tires and slow ones less. Switch it on for fuel and tires apart in the **By driving style** row (**fast laps cost more**), and set it under **Driving style**:

| Setting | What it does | Default |
|---|---|---|
| **Reference** | What a lap is judged against: **Own best lap in the run** or **Fastest lap of all drivers in the run**. | **Own best lap in the run** |
| **Factor at the reference or faster** | The normal amount is multiplied by this for a lap as fast as the reference or faster. | 1.5 |
| **Factor for slow laps** | The factor for slow laps. | 0.7 |
| **Slow from (% over the reference)** | From how much slower than the reference a lap is slow. Between the reference and this, the factor goes down evenly. | 20 |

The first lap without a reference, laps with a pit stop, a pause or chaos, and laps that do not count use the normal amount.

The **TV big screen**, the **Phone** and both **Driver cockpit** designs show below the tank and the tires:

- what the last lap used, as economical, normal or thirsty;
- about how many laps are left at the pace of the last three laps, e.g. "lasts about 8 more laps".

## Driver changes at a pit stop

For teams, the race profile can make a planned driver change wait for the car's next pit stop: see **At a change** in [Driver changes in a run](drivers-cars-teams.md#driver-changes-in-a-run).

## In the results

Results keep every pit stop, every tire change, the rain and the fuel and tire levels lap by lap, so a replay shows the tanks and tires as they were. See [Results and analysis](results-and-analysis.md).
