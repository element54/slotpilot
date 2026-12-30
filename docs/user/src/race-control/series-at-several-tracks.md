# A series at several tracks

This page helps several clubs drive one race series, each on its own track with its own SlotPilot.

The series travels as a **series package**: one ZIP file with everything the next track needs to go on. After each race day it goes to the next track, on a USB stick or by e-mail. Every track then has the whole series: the race days, the results and the same table.

Every track needs SlotPilot 0.4.0 or newer. Exporting and importing need a login as race control. How to plan and drive a series is on the page [Series and race days](series-and-race-days.md).

## From track to track

1. One track [makes the series](series-and-race-days.md#making-a-series) with its drivers, its plan and all its dates. The others do not make it again: they get it with the package. For a race day at another club, leave **Track** at **Chosen when it begins**.
2. It drives its race day, exports the series package and gives it to the next track.
3. The next track imports the package, clicks **Drive** beside its own race day and begins it on its own track.
4. Afterwards it exports the series package and passes it on.
5. After the last race day, everyone imports the last package. All tracks then show the final table.

Always pass on the whole series, never single race days. If every track imports before it exports, the newest package has everything, and nobody needs the older ones.

## What is in the package

- the series with its points scheme, its plan and all its race days, driven and planned;
- the drivers, cars and teams that take part, with photos and melodies, but not the rest of the club;
- all results of its race days, with every lap;
- the race profiles it drives by;
- the names, lane colours and logos of the tracks.

Not in it are the lap log, certificate designs, logins and how a track is wired.

> **Note:** The package holds personal data: names, photos and birth dates. Give it only to the clubs that take part, and delete copies you no longer need, e.g. on a USB stick or in a mailbox.

## Exporting

1. Open the series in the tab **Series** of **Series & race days**.
2. Click **Export series package**. Your browser saves a file such as `slotpilot-series-club-cup-2026-12-30.zip`.

![The page of a series with the buttons Export series package and Import series package, below them the standings and the race days at two tracks, the one at the other track imported.](../images/race-control/series-package-export.png)

While a race day of the series is under way, it cannot be exported. Finish the day first.

## Importing

You can import in setup, while no run is under way.

1. In the tab **Dates** or **Series**, or on the page of the series, click **Import series package …**.
2. **File**: choose the ZIP file or drag it onto the page. SlotPilot checks it and shows which series it is, how many race days it has and when it was exported.
3. **Matching**: say [who is who](#who-is-who). This step appears only if somebody in the package is not known here yet.
4. **Preview**: look at [what changes](#the-preview).
5. Click **Import now**.

Until then nothing has changed here. Leave the page if you do not want the package after all.

### Who is who

A driver of the series may have been on your list for years, because they race at both clubs. Matching makes sure that they do not end up there twice. The same goes for cars and teams.

![The step Matching: a driver who is still open, as two here have that name, a new driver with a similar name here, and below them the drivers and cars recognised and new.](../images/race-control/series-package-matching.png)

- **Open**: several here may be meant. Choose one of them or **Create new**; the import waits until none is open.
- **Similar here**: the name is spelled a little differently, e.g. "Elena Ricci" and "Elena Rizzi", or the birthday is the same. **Create new** is chosen. If it is the same person, choose them instead.
- **Recognised**: same name, and nothing speaks against it. Open the list and check it: two people may have the same name.

SlotPilot remembers the choice. The next package asks only about those who are new in it.

### The preview

The first line sums up what comes, e.g. "1 new result, 3 changes, 1 conflict". Below it:

- **Different here and in the package**: both tracks changed the same thing, e.g. a driver's short name. You see both sides, and the newer one is chosen. Click the other side to take that instead.
- **Deleted here**: you deleted it, the package still has it. It stays deleted unless you tick it. Tick a deleted driver too if you want them back on the list; results name them either way.
- **Everything else**: what is new, changed or stays as it is. Open a line for the details; where there is a tick box, you can leave something out.

![The step Preview: the line that sums up, a driver whose short name was changed at both tracks, with both sides beside each other and the newer one chosen, and everything else below.](../images/race-control/series-package-preview.png)

What only one track changed is not asked about: the change is kept. If both gave penalties in a race in heats, but in different heats, both count, and SlotPilot works out the overall result anew. A race day already driven here stays as it is, and results come with their race day.

Whether a result counts is decided by the track that drove it. If it deletes the result, the points go at every track with the next package. If another track deletes it, they go only there, and the preview here says that it still counts. The tables then differ until it is deleted here too.

What you chose goes along with your next package, and the other track gets it without being asked.

## What is where afterwards

| Where | What you see |
|---|---|
| **The series** | The table with all race days, the same at each track. Drivers are named as in the newest result. |
| **Results** | The results of the other tracks, marked **imported**, at the time they were driven. You can show, print and replay them. |
| **Statistics** | They count. Under **Track** you can choose the other track by its name. |
| **Records** | They do not count: records are only what was driven here. |
| **Race days** | One driven at another club shows that track's name. It stays closed here: only the club that drove it can open it again. |
| **Printouts, certificates and replays** | Those of a race day at another club show its logo, unless you have set a [logo for printouts](results-and-analysis.md#logo-for-printouts). |

## If somebody was matched wrongly

1. Open the driver, car or team under **Drivers**, **Cars** or **Teams** and click **Release connection**.
2. Import the package again. SlotPilot asks once more who it is; choose the right one or **Create new**.

With that import, the results from the other tracks go to the new choice; the preview names them. Results driven here stay as they are.

## If packages cross

- **A package twice, or an old one after a newer one**: nothing is counted twice and nothing newer is lost. The preview says **Everything here is up to date already.**
- **Two tracks drive or change something at the same time**: each imports the other's package. The race days of both are then at both; only what both changed differently is shown for you to choose.
- **Something went wrong**: a backup is made before every import, and the last page names it. See [Backup and restore](../operations/backup-and-restore.md#automatic-backups).
