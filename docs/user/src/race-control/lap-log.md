# Lap log

SlotPilot keeps every lap driven on the track, one by one: who drove it in which car, when, on which lane and how fast. That includes the laps of runs you discard or restart, and those driven while no run is under way. Results, records and statistics do not depend on it.

Race control and administrators open it under **Race control** → **Lap log**. Nobody else sees it.

![The lap log with its filters, the totals of the laps chosen and the table of laps, among them laps of a race, of a discarded run and of free driving with an unknown driver.](../images/race-control/lap-log.png)

## The table

The newest laps come first; **Load older** at the end shows more. Click the run of a lap to open its result.

- **Filters:** by period, track, lane, what the laps were driven in, driver, car, outcome and origin. **Unknown** under **Driver** shows the laps nobody is known to have driven.
- **Totals:** above the table are the number of laps chosen, how many of them counted in a result, the time driven and the distance.
- **CSV:** downloads all laps chosen, with more details than the table shows, such as sector times, place, fuel and tires.

What SlotPilot does not know shows as **Unknown** or a dash; it never guesses. For example, the lane length is missing for laps from results saved before there was a lap log.

**Outcome** says what became of a lap:

| Outcome | Meaning |
|---|---|
| **Counted** | It counts in the saved result. |
| **Taken off** | Driven, but taken off by a penalty or a correction. |
| **Run discarded**, **Run restarted** | You discarded or restarted its run. |
| **Result deleted** | Its result was saved and deleted later. |
| **No run** | [Free driving](#free-driving). |
| **Under way** | Its run is not over yet. |

Runs with the simulator are left out. After an update SlotPilot takes over the laps of the results saved before; you can race meanwhile. The laps are in every backup. Laps of another race program come in with a [data import](../operations/data-import.md); they have the origin **Imported**.

## Free driving

Laps driven while no run is under way are kept too: in setup, between runs or heats and after the end. Their driver, team and car are always unknown, as SlotPilot cannot know who drives, and you cannot add them later. They count for the track alone, never for records or a driver.

- A lap counts when a car passes the line twice, no sooner than the lane's minimum lap time and no later than three times its usual lap time. As long as SlotPilot knows no lap time of the lane, for example after a start of the service, the limit is 30 s. After longer the car stood, and the next lap begins.
- Pauses, the entry of metre laps and the pages that test the track or a connection leave no laps.

Administrators switch this off with **Count free driving** on [The Results & printing page](results-and-analysis.md#the-results--printing-page).

## Passes that did not count

The second tab sums the passes at start/finish that made no lap, by lane and reason, such as passes under the minimum lap time or during a pause. **Hint** names lanes to look at:

- **The sensor may report cars twice:** many passes come right after another. Check the sensor and its debouncing.
- **The minimum lap time may be too long:** many passes come shortly before the minimum lap time ends, so real laps may be lost. Check it in the [track profile](track-profiles.md#lanes).

## Deleting laps

The laps are kept for good, and they show who drove when. Administrators can delete a period under **Delete laps** at the end of the page:

1. Choose the last day under **Up to and including**, and the first day under **From** unless everything before is to go.
2. Click **Delete laps …**. The question tells how many laps, runs and uncounted passes go.
3. Click **Delete**.

A run goes as a whole if it began in the period; the run under way stays.

- **What goes:** who drove which lap when, and the passes that did not count.
- **What stays:** results, records and statistics, and the number, time and distance of the laps per day, track and lane, so the totals of the track stay right.

The laps do not come back, not even if you correct a result of a deleted run later. Only [restoring a backup](../operations/backup-and-restore.md#restoring-a-backup) made before brings them back.

## If the laps cannot be written

If the laps cannot be written, e.g. because the disk is full, race control sees "The laps driven cannot be written to the lap log right now." The run and its result go on without them. SlotPilot keeps trying, and the message goes away once it works again. Do not stop the service before that, or the laps still waiting are lost.
