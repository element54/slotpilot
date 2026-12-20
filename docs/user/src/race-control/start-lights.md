# Start lights and false starts

This page explains when the start lights count down, in which start mode, how they look, what a false start does and how reaction times are taken.

![The start lights over a race view: five columns of red lights, three of them lit.](../images/race-control/start-lights.png)

On a Carrera Digital Control Unit its own start lights count down at every start and resume, whatever the race profile says, and a false start counts down again: see [Carrera Digital Control Unit](../operations/hardware/carrera-control-unit.md#start-lights).

Start lights count down before a start, in the start mode the race profile chooses. With the **Five-light start**:

1. Five red lights come on, one per second.
2. They go out after a random wait of 0.2 to 3 s. Lights out is the start.
3. Then they show green for a moment.

During a pause they show yellow.

They show on the **Race** page, in every race view with tones, and on lamps at the track if the track profile wires them.

## Start modes

The race profile's **Start lights** tab (with **Use start lights** on) chooses a start mode for each occasion:

- **Before every race and every heat**;
- **Before every qualifying run**;
- **Before resuming after a pause or chaos**.

The start modes are **Five-light start**, **Traffic light**, **Drag tree Sportsman**, **Drag tree Pro**, **Start by race control** and **Le Mans start**; the Le Mans start only before a race. **None (at once)** starts or resumes without a countdown.

How each start mode counts down:

| Start mode | Countdown | Start |
|---|---|---|
| **Five-light start** | five reds, one per second, then a random wait of 0.2 to 3 s | lights out, then green for 3 s |
| **Traffic light** | red, then red and yellow, then red and yellow again, one second each, no random wait | green after 3 s |
| **Drag tree Sportsman** | dark for a random 0.2 to 3 s, then the three ambers one after the other, 0.5 s each | green 0.5 s after the third amber |
| **Drag tree Pro** | dark for a random 0.2 to 3 s, then all three ambers together | green 0.4 s later |
| **Start by race control** | none | green at once when you click **Start** |
| **Le Mans start** | "Drivers to your start positions" is announced; dark for a random 3 to 8 s, with the track power off | green |

A Le Mans start is for drivers who stand away from their controllers: they run to them at the green, and since the wait is random, nobody can leave early. The track power stays off until the green, even with **Track power on while the lights count down**.

> **Note:** Race profiles saved before there were start modes keep their start lights: an occasion that was on is **Five-light start**, one that was off is **None (at once)**.

## Lamps at the track

Each start light the track profile wires has a type (see [Start lights](track-profiles.md#start-lights)) and shows the start modes of its type:

| Start mode | Five-light start lights | Traffic light | Drag tree |
|---|---|---|---|
| **Five-light start** | countdown and green | dark | dark |
| **Traffic light** | dark | countdown and green | dark |
| **Drag tree Sportsman**, **Drag tree Pro** | dark | dark | countdown and green, red on a false start |
| **Start by race control**, **Le Mans start** | green | green | green |

A light stays dark for a start mode it cannot show, so a track can have lights of several types and the race profile chooses which one counts down. During a pause every light shows it, whatever the start mode: five-light start lights and a traffic light their yellow, a drag tree its three ambers.

A light shows a start mode only with the lamps it needs; a lamp left empty in the track profile is not there:

| Start mode | Shown whole with | Shown in part with |
|---|---|---|
| **Five-light start** | at least one red: with fewer than five, the reds there come on in turn and go out at the start | only the green: the start, but no countdown |
| **Traffic light** | red, yellow and green | some of them |
| **Drag tree Sportsman** | all three ambers and green | some of them |
| **Drag tree Pro** | at least one amber (all come on together) and green | an amber or the green |
| **Start by race control**, **Le Mans start** | green | (stays dark without green) |

A drag tree's red is not needed: it only shows a false start.

Two hints tell you which lights these are for the track profile chosen in setup:

- In the race profile's **Start lights** tab, below each start mode:
  - **Shown by:** the lights that show it;
  - **Shown in part, as lamps are not wired:** those that miss lamps it needs;
  - **Stays dark:** those that don't show it.

  For example "Shown by: start light 1 (Five-light start lights, Due). Stays dark: start light 2 (Drag tree, LED board)." The lights are numbered as on the track profile's **Start lights** tab. Without start lights at the track there is no hint.
- On the **Race** page, before a race or heat, a qualifying run or a mini race, race control sees which lights stay dark at that start and which show it only in part, e.g. "At the next start (Traffic light) these start lights stay dark: start light 1 (Five-light start lights, Due)." Nothing shows when every light can show it whole.

A drag tree's red shows a false start in a drag start mode: while the lights count down, and up to 3 s after the start (**Only announce it**) or after the start was called off (**Call off the start**).

A controller with start lights of its own counts down on five-light start lights in every start mode.

## On the screens

The **Race** page and the race views always draw the light of the start mode:

| Start mode | What the screens show |
|---|---|
| **Five-light start** | five columns of two lights; the reds come on one by one |
| **Traffic light** | one traffic light: red, then red and yellow, then green |
| **Drag tree Sportsman**, **Drag tree Pro** | one tree for all lanes, from the top three ambers, green and red: dark while it waits, then the ambers one after the other (Sportsman) or all three together (Pro), then green; the red after a false start |
| **Start by race control** | one lamp that turns green |
| **Le Mans start** | **Ready** while the drivers get ready, then one green lamp |

During a pause the same light shows small at the top and flashes yellow: the yellow of the five-light start lights and the traffic light, all three ambers of the drag tree, the one lamp of a start by race control or a Le Mans start.

The light shown during a pause is that of the start mode the run was started with.

The race views beep at every step of a countdown (each red, each step of the traffic light, the ambers) and sound the start at the green, also of a start by race control. A Le Mans start sounds a loud horn instead, so the drivers hear it from where they stand. These tones are the display's **Start light tones** (see [Sound on a display](race-views.md#sound-on-a-display)).

## False starts

A car that passes start/finish while the lights count down makes a false start, also while they are still dark before a drag tree's ambers or a Le Mans start. A start by race control has no countdown and so no false start. The race profile says what happens:

- **Call off the start**: the countdown stops and "False start: … Start called off" is announced. Click **Start** again.
- **Only announce it, the start goes ahead**.

Either way the race views mark the lane of the false start red with "False start", where they mark a driver at the finish: until 3 s after the start, or for 3 s after the start was called off. A drag tree also lights its red. After a start called off, the start lights themselves go from the screens, so the marked lanes show.

The race profile can also give an automatic penalty for a false start (see [Penalties and corrections](penalties-and-corrections.md)).

With **Track power on while the lights count down** (on by default), a driver who leaves too early makes a false start. Switched off, the power comes only with the start.

For 2 s after a pause began (**Grace time after a pause (s)**), a pass while the lights count down to resume is no false start, since the cars still roll out.

> **Note:** A controller with start lights of its own, such as a digital system, times the countdown itself and judges false starts itself.

## Reaction times

After every start through a start mode, SlotPilot times each driver's reaction: from the green to the car's first pass at start/finish or a timing point. That holds for races, heats, qualifying runs (one at a time: each driver's own run) and mini races, in every start mode. It does not hold for a resume after a pause or in practice.

- A pause ends it: a driver who had not passed yet gets no reaction time.
- The race views show each driver's reaction time at their lane for 5 s, "Best start" highlighted for the fastest (see [Race views](race-views.md)).
- In a [pursuit race](race-formats.md#pursuit-start) each driver's reaction counts from their own green, also when it comes after a pause; the start lights count down only to the first green (see [Racing it](race-formats.md#racing-it)).
- "Best start: …" is announced once per start, as soon as every driver has reacted, at the latest 10 s after the green; of drivers on exactly the same time, the one on the lower lane.
- The reaction time is saved with the result, in the column **Reaction** and in the event log, also printed and in the CSV (see [Results and analysis](results-and-analysis.md)).
- The statistics show each driver's best and mean reaction time (see [Statistics](records-statistics-certificates.md#statistics)).

Without timing points and with the grid behind the line, the reaction time is in effect lap 1. With a Le Mans start it includes the run to the controller.
