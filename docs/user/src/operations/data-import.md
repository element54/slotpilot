# Data import

This page helps you take your old results, laps, drivers and more along when you change to SlotPilot from another race program, and take an import back if it did not come out as you wanted.

Everything is on **Admin** → **System** → **Data import**, for administrators. Importing is only possible in setup: no run under way, no start lights counting down and no interrupted run offered.

- [What can be imported](#what-can-be-imported)
- [Before you start](#before-you-start)
- [Step by step](#step-by-step)
- [Driver or team?](#driver-or-team)
- [Tracks](#tracks)
- [Both formats](#both-formats)
- [Records and statistics](#records-and-statistics)
- [Undoing an import](#undoing-an-import)
- [Independence from Cockpit-XP](#independence-from-cockpit-xp)

## What can be imported

SlotPilot reads the files of **Cockpit-XP**. That program changed its database at some time, so there are two formats:

| Format | The files are usually in |
|---|---|
| **Cockpit-XP (SQLite)** | the folder `Database.sqlite` |
| **Cockpit-XP (Paradox)**, of older versions | the folder `Database` |

What is taken over:

| Kind | What it becomes |
|---|---|
| **Drivers and teams** | [Drivers and teams](../race-control/drivers-cars-teams.md), as you map them |
| **Cars** | Cars |
| **Tracks** | [Track profiles](../race-control/track-profiles.md), or only a name with the results |
| **Race templates** | [Race profiles](../race-control/race-profiles.md), without track, drivers and points |
| **Points tables** | Points schemes for [race series](../race-control/series-and-race-days.md#the-points-scheme) |
| **Races** | [Results](../race-control/results-and-analysis.md) with their lap times, where they are known |
| **Practice and laps without a result** | Laps in the [lap log](../race-control/lap-log.md) |
| **Race series** | Race series with their race days, only if you switch it on |

What is not taken over, as it has no match in SlotPilot: fuel profiles, templates of penalties, settings and the look. The page lists what your files hold of these.

SlotPilot never guesses: laps it cannot match to a result for certain go into the lap log without one, and what is not known shows as **Unknown** or a dash.

## Before you start

- Quit the other program. As long as it runs, its files may be incomplete, and SlotPilot refuses them.
- Have its folder at hand on the computer whose browser you use, or a ZIP file of it. Phones often cannot choose folders; choose the files or a ZIP there.
- The other program and its files are not changed. The service gets a copy of the files needed, and deletes it when you are done, at the latest an hour after it was last used.

## Step by step

Click **Import data …**. The steps are at the top; you can go back to an earlier one at any time without uploading again. If you reload the page, you go on where you were.

1. **Format:** choose the format. The page shows which folder the files are in and what they are called.
2. **Files:** choose the folder, the files or a ZIP. Only the files the format needs are uploaded. If they fit the other format, the page offers to switch; if one is missing, it says which.
3. **Choice:** choose what to take over.
   - Tick the kinds. Beside each is how much is **New**, how much would be **Completed** and what is **Already there**.
   - Narrow it to a period or to races with certain drivers.
   - Under **Races**, untick single races or whole years. Search by date, track or name.
   - The page says in which time zone it takes the times: that of the computer the service runs on.
4. **Mapping:** say who the names are (see [Driver or team?](#driver-or-team)) and what becomes of the [tracks](#tracks).
5. **Import:** check what will happen and click **Import now**.

![The step Choice of a data import: the kinds with how much is new, the filters for period and drivers, and the list of races by year.](../images/operations/data-import-choice.png)

SlotPilot makes a [backup](backup-and-restore.md) first. The import takes everything or, if something goes wrong, nothing. It goes on even if you leave the page; no run can start meanwhile.

Afterwards the page shows what came in, with links to the results and the lap log. In the results list, such results are marked **imported**; administrators get from there to the import.

## Driver or team?

The other program only knows names, whether they are a driver or a team. So you say what becomes of each name that occurs in your choice:

| Choice | What happens |
|---|---|
| **Driver**, **Team** | A new one is made. A team made this way has no members. |
| **Same as another name …** | Both names become the same, for example after a typing error. |
| **Already in SlotPilot …** | The results go to a driver or team you have. |
| **Leave out** | The races stay whole, with **Unknown** in place of the name. |

![The step Mapping of a data import: each name with starts, laps and years, what it becomes and what that is based on.](../images/operations/data-import-names.png)

SlotPilot proposes something for each name. **Known** means that it was mapped before or that there is a driver or team of that name. **Guess** means that it only looks that way, with the reason beside it if there is one: check these. The starts, laps and years help.

Your mapping is kept for the next import, also when you undo one. Importing again does not change who drove in races already there: undo the import first, then map anew.

## Tracks

For each track, choose:

- **a track in SlotPilot**: the results count as driven on it;
- **New track**: a new track profile with its lanes, lap length and minimum lap time. It gets the simulator as its device. Set up the [connections](../race-control/track-profiles.md) by hand afterwards, as the other program does not say for certain what each output switches;
- **Keep only the name**: the results name the track, without a track profile.

## Both formats

If you have files of both formats, import both, one after the other. Which one is first makes no difference:

- A race that both have is there once. What one of them lacks, such as single lap times, the other completes.
- Importing the same again changes nothing. So you can also import again later, when the other program has more races.
- Races corrected or deleted in SlotPilot stay as they are. A deleted race only comes back if you tick it in the list.

## Records and statistics

- **Records:** imported laps do not count for the [records](../race-control/records-statistics-certificates.md) at first, as old times may be wrong, for example when a sensor missed the line or cars cut a corner. Switch **Laps count for the records** on for a track and enter the shortest lap time you believe. Practice never counts.
- **Statistics:** imported races and practice count for their drivers, cars and teams.
- **Best laps:** many results of the other program name a best lap but not the single lap times. That best lap counts for the driver, or for the team if the entry was a team's. If nobody knows who drove, it does not count. Best laps too short to be real ones, for example when a sensor got it wrong, do not count in the statistics: those shorter than the shortest lap time you entered for the records, or, if you entered none, those under half the usual lap time of the track. The usual lap time is known once the track has 100 laps with a time; until then every best lap counts. The laps still count, and the result itself keeps showing the time.
- **Race series:** with **Take over race series**, race days whose points one points table gives exactly become a series with race days. The page names the other days.

## Undoing an import

![The Data import page with the list of imports made.](../images/operations/data-import.png)

1. Click **Undo** in the row of the import.
2. Read what goes and what stays.
3. Click **Undo** to confirm. SlotPilot makes a backup first here too.

What happens:

- Everything the import brought goes: results, laps, and the drivers, teams, cars, tracks and profiles made for it.
- What another import brought as well stays, as that one has it.
- What you use elsewhere or have changed since stays too, for example a driver who is in a new result. The page names it.

> **Note:** Corrections and penalties you gave in imported races are lost with them, and so are their places in race series. The page says how many races that concerns.

## Independence from Cockpit-XP

SlotPilot is an independent project, not affiliated with or endorsed by the makers of Cockpit-XP. Cockpit-XP is a name of its owner.
