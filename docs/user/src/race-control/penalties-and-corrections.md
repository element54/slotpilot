# Penalties and corrections

This page helps you give penalties and take them back, and correct laps the sensor counted wrong, during a run and afterwards.

- Penalties: [kinds](#kinds-of-penalty), [giving one](#giving-a-penalty-during-a-run), [stop and go](#stop-and-go), [automatic penalties](#automatic-penalties), [taking one back](#taking-a-penalty-back), [settings](#penalty-settings).
- [Lap corrections](#lap-corrections) for missed or extra passes.
- [After the run](#after-the-run-saved-results): changing a saved result.

Both are for race control. Each penalty and correction is logged in the run's event log and in the race control log (see [Logs](../operations/logs.md)).

## Kinds of penalty

| Kind | What it does |
|---|---|
| **Time penalty** | Adds seconds to the driver's total time, which places drivers with equal laps. In a consistency race it adds to the spread. |
| **Laps deducted** | Takes laps off, at most 10,000 at once. In a lap race the goal must be reached with the laps left after the deduction. In a qualifying it strikes the driver's best laps. If an imported qualifying has no single lap times, no best lap is left then, as nobody knows the second best; taking the penalty back brings it back. |
| **Stop and go** | The driver must stop and stand for a while within a few laps; see [Stop and go](#stop-and-go). |
| **Disqualification** | The driver's passes no longer count and the lane counts as done. The driver is placed last and marked **DSQ**. |

Races and mini races take every kind. A qualifying takes only laps deducted and disqualification. Practice has no penalties.

## Giving a penalty during a run

Once a run has started, each driver's row in the standings of the **Race** page has the buttons **Penalty** and **Correction** at its end, with less room only their icons, a hammer and a pencil.

1. Click **Penalty** at the driver's row. The form **Penalty for …** opens beside the standings, in a narrow window above them, and the row is marked.
2. Either click a penalty of the race profile's **Penalty catalog**, which gives it at once, or give one freely:
   1. Choose the **Kind of penalty**.
   2. Enter the seconds or laps.
   3. Enter a **Reason (optional)**, at most 60 characters.
   4. Click **Give penalty**.

The form closes once the penalty is given. **Cancel**, the cross or **Esc** close it without one; the run goes on meanwhile. The form stays with its driver when the places change, and closes when the run or heat it was opened for is gone.

A disqualification asks first. The penalty is announced with the driver's name.

The standings show what a driver has:

- added time ("+… penalty");
- laps deducted ("−1 lap");
- a stop and go to serve;
- or **DSQ**.

The list **Penalties and corrections** beside the standings (**Penalties and corrections · heat …** in a race in heats, **· group …** in a qualifying in groups) shows every penalty of the run, the latest first, with the lap it was given in, where it came from if automatic, and its status: **in force**, **to serve**, **served**, **not served, time added** or **taken back**. The lap corrections follow below the penalties.

![The standings with the row of Mia Lindqvist marked, and beside them the form for a penalty for this driver, with a button per catalog penalty and the fields for a free one, above the list of penalties and corrections, each with its button to take it back.](../images/race-control/penalties-panel.png)

## Stop and go

A stop and go must be served within a number of laps by standing at the penalty point for a set time.

The penalty point is the lane's refuel point if it is apart from start/finish, else start/finish.

- Every new arrival at the penalty point starts the stand again. Refuelling goes on meanwhile.
- The standings count down: "Stop & Go · 2 laps left", "Stop & Go · this lap", then "Stop & Go · standing 3 s" while the car stands.
- Served, it is announced: "… has served the stop and go".
- Not served in time (a lap too many, the driver's finish or the end of the race), it turns into a time penalty.

The form shows the rules of the race profile, e.g. "Stop and go: stand 5 s at the refuel point or on start/finish within 3 laps; else a 20 s time penalty."

## Automatic penalties

Some penalties are given by SlotPilot itself, marked in the list with where they came from:

- **automatic: false start**: for a pass on red, if the race profile gives a penalty for it. It is given when the lights go out, after a start called off at the next one. Between two heats, groups or runs it also waits if the service stops meanwhile.
- **automatic: chaos button**: for pressing the lane's own chaos button, if the race profile gives one. It is given at once. If several lanes share the button, each lane with a driver gets it.
- **automatic: pit stops**: for pit stops beyond the most allowed, or for each required stop missing (see [Fuel and pit stops](fuel-and-pit-stops.md)).
- **automatic: driver changes**: for a rule of team driver changes broken (see [Drivers, cars and teams](drivers-cars-teams.md)).

> **Note:** Laps on an empty tank, worn tires or the wrong tires for the weather may also cost time, as the race profile says (see [Fuel and pit stops](fuel-and-pit-stops.md)). That time adds to the driver's penalty time in the standings but is not a penalty in the list.

## Taking a penalty back

Click **Take back** beside the penalty in the list and confirm. It stays in the list, struck through, as **taken back**. You can take back any penalty, also automatic ones.

## Penalties in races in heats

A penalty goes to the heat on show: the heat under way, or between heats the heat just driven.

- It changes that heat's result and the overall standings.
- It never seeds the final again.
- In a tournament bracket it changes no pairing (see [Tournament brackets](brackets.md)).

## Penalty settings

The race profile's **Penalties** tab sets (see [Race profiles](race-profiles.md)):

| Setting | What it does | Default |
|---|---|---|
| **Stop and go: stand (s)** | How long the car must stand. | 5 |
| **to serve within (laps)** | How many laps the driver has to serve it. | 3 |
| **else time penalty (s)** | The time penalty if it is not served. | 20 |
| **Penalty catalog** | Penalties with a **Name** (at most 60 characters), a kind and an **Amount**, offered to race control as buttons. Add one with **Add a penalty to the catalog**. | empty |
| **For a false start** | An automatic penalty for a false start. | **no penalty** |
| **For pressing the lane's own chaos button** | An automatic penalty for the lane's own chaos button. A button that several lanes share costs each of their drivers the penalty. | **no penalty** |

## Lap corrections

A lap correction fixes laps the sensor counted wrong, e.g. after a missed pass.

You can correct laps in races, mini races, heats and qualifying, during the run and afterwards. Practice has none.

| Correction | What it does |
|---|---|
| **Add a lap: split a lap in two** | For a missed pass: the lap is split into two laps of half its time each. |
| **Strike a lap** | The lap no longer counts; its time goes into the next lap. Striking the last lap makes the lap under way count from the pass before. |
| **Change a lap time** | Sets a lap's time. Its pass moves, and the next lap gets the difference, so only a change of the last lap changes the total time. |
| **Add or take off laps** | Adds or takes off laps without times, at most 10,000 at once. |

To correct laps during a run:

1. Click **Correction** at the driver's row in the standings of the **Race** page. The form **Correction for …** opens as the one for a penalty does.
2. Choose the **Correction**.
3. Enter the **Lap**, and the **Time (s)** for a changed lap time or the **Laps (+/−)** to add or take off. "Last laps: …" shows the driver's last laps, to find the lap.
4. Click **Correct**.

Laps count from 1 as they stand now, with the corrections made before.

![The form for a correction with the kind of correction, the lap and the driver's last laps, and below it the list with a penalty and a split lap, each with its button to take it back.](../images/race-control/corrections-panel.png)

What else to know:

- **Only the latest** correction of a driver can be taken back: click **Take back** beside it and confirm.
- **Fuel and stop and go** go by the laps really driven, not by the corrected ones.
- **Finishing**: a correction that reaches the goal finishes the driver at their last pass. A finished driver stays finished.
  - Laps added by hand have no time, so the driver is placed as below, not by that pass.
  - With **After the leader: finish at the next pass**, a correction finishes a driver only as a pass would, so correcting a lap of a driver still racing never ends their race early.
- **Laps added by hand**: on the same laps, a driver with laps added by hand comes after every driver who drove all of their laps, also when the added lap stands for a pass the sensor missed. This holds in races, in the places of a race in heats and in the duels of a tournament bracket.
  - If the car drove on after a missed pass, **Add a lap: split a lap in two** at its next pass instead: the split laps keep their times.
  - A run begun before this rule (with an earlier SlotPilot) keeps the earlier one when it is continued after a crash: there the laps added count as completed at the driver's last pass.
- **Qualifying**: corrections change the laps and the best lap. A lap struck must be driven again; a lap split off counts. Where a driver has several runs, a correction belongs to the run it was given in, and so does a penalty.

## After the run: saved results

Where you give and take back penalties and corrections depends on where the run is:

| The run | Where |
|---|---|
| Still on the **Race** page, also once it is over | On the **Race** page. |
| After **Set up next** or a new run | On the result's page under **Results**. Penalties and corrections there change the saved result, its places and everything worked out from it. See [Results and analysis](results-and-analysis.md). |

In a saved result:

- you choose the **Driver** in the form;
- a stop and go is turned into a time penalty at once, of the seconds under **Stop and go afterwards: time instead**;
- of a qualifying in groups, a driver who drove in several has a choice of the **Group** the penalty or correction is for;
- the overall result of a race in heats takes only a disqualification; give time and laps on its heats.

### A race in heats

Give the penalty or correction on the result of the heat it belongs to. SlotPilot then works out the overall result and the standings after each heat anew, as it does during the race, and so do the table of the series, the statistics and the certificates. A message below the list says so and links to the overall result.

- **A final already driven keeps its drivers.** They stay ahead of everyone else, in the order of the final, also if the heats would now have sent somebody else there.
- **In a tournament bracket** whoever has driven the next round stays the winner of the duel before. The last duels can still turn.
- **A disqualification in the overall result** stays, and so do the texts of its certificates.

If the message says that the overall result stays as it was, SlotPilot could not be sure of it:

- **Not all heats are saved**, for example because one was deleted or the overall result came alone from elsewhere.
- **The overall result does not follow from the saved heats**, for example because an older version worked it out by other rules.

The heat itself is changed all the same. If a driver should lose their place in the overall result, disqualify them there.
