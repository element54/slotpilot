# Drivers, cars and teams

This page helps you keep your drivers and cars, put them on the lanes before a run, and race in teams that share a car.

- [Drivers](#drivers), [Guests](#guests), [Cars](#cars) and their [Winner melodies](#winner-melodies);
- [Export and import](#export-and-import) between installations;
- [Putting drivers on the lanes](#putting-drivers-on-the-lanes) before a run;
- [Teams](#teams) and [Driver changes in a run](#driver-changes-in-a-run).

Drivers, cars and teams each have a page under **Race control** in the menu: **Drivers**, **Teams** and **Cars**. Race control and administrators manage them.

For somebody who only drives today, just type the name when you set up a run: see [Guests](#guests). Guests can also sign themselves up from their phones: see [Guest sign-up by QR code](guest-sign-up.md).

## Drivers

Open **Race control** → **Drivers**. The list shows each driver's photo (or short name), **First name**, **Last name**, **Short name**, **Spoken name** and **Birth date**.

To add a driver:

1. Click **New driver**.
2. Fill in the fields (see the table).
3. Click **Save**.

| Field | What it is for |
|---|---|
| **First name** | Required. Race views show it large, and announcements call the driver by it. |
| **Last name** | Optional. Race views show it smaller below the first name. It is only shown, never announced. |
| **Short name (3 characters)** | Required, exactly 3 characters without spaces. Filled in from the name as you type; change it if you like. Shown where there is little room, e.g. in place of a missing photo. |
| **Spoken name** | Optional. Only if announcements should not say the first name, e.g. a nickname or a spelling that sounds right. |
| **Birth date** | Optional. It tells drivers of the same name apart, see [Drivers of the same name](#drivers-of-the-same-name). |
| **Winner melody** | Optional. See [Winner melodies](#winner-melodies). |

In a driver's row:

- the photo button (**Choose photo**) adds or changes the driver's photo, and **Remove photo** takes it off;
- **Statistics** opens the driver's statistics (see [Records, statistics and certificates](records-statistics-certificates.md));
- **Edit** and **Delete**; a click elsewhere in the row edits the driver too.

### Drivers of the same name

Two drivers may have the same name (upper and lower case and extra spaces do not count). Give them a birth date, and SlotPilot tells them apart:

- **Where you pick a driver**, e.g. on a lane or in a team, the year of birth stands behind the name: "Jonas Keller (1987)". A driver without a birth date gets the short name there: "Jonas Keller (JKE)". If that is not enough, more follows, up to the full date.
- **In race views, results and tables**, the year stands behind the name if both drive in the same run: on its lanes, in a race in heats, or in its teams. A driver without a birth date shows the name alone. A saved result keeps the names and years as they were at the run.
- **Announcements** never say the year. Give one of the two a **Spoken name**.

> **Privacy:** Only race control and administrators see the full birth date: on the **Drivers** page, in its exports and when importing drivers. If race control is open to everyone, so is the birth date. Everyone who can open the race views and results sees at most the year of birth, and only of drivers who share their name with another in the same run. Who is a guest shows there nowhere. The name of a guest you typed is kept until you delete them, and in results after that too. The birth date is also in SlotPilot's backups. Enter it only if you need it, and keep exports and backups safe.

### Guests

A guest is a driver you entered in setup by typing the name (see [Typing a name](#typing-a-name)), or who signed up by QR code. Guests count everywhere like any other driver: in results, records, statistics and series. Only race control sees who is a guest:

- the lists you pick a driver from show **Guests** in a group of their own, below the drivers;
- on the **Drivers** page and in the list of a race in heats they are marked **Guest**.

The list beside the search on the **Drivers** page shows **All drivers**, **Regular drivers** or only the **Guests**. In a guest's row, **Make a regular driver** takes the mark off, e.g. once they join the club.

SlotPilot never deletes a guest by itself. To clear up:

1. Open **Race control** → **Drivers** and choose **Guests** beside the search. **Last drove** shows when each guest last drove; click it to sort by it. **never** means there is no saved result with them.
2. Tick the guests to delete, or **Select all shown**, which goes by the search.
3. Click **Delete selected** and confirm.

Their results stay and keep the names, but no longer count for the statistics of a driver. If some could not be deleted, the page says which and why.

### Photos

The race views show the driver's photo, e.g. on the TV big screen and the winner screen.

- **Files**: JPEG, PNG, WebP, HEIC or SVG, up to 25 MiB.
- **From a phone**: take them straight from it. HEIC is converted in the browser, and large photos are scaled down.
- **Kept safe**: SlotPilot keeps raster photos upright and without their hidden camera data, and makes SVG drawings safe before keeping them.

## Cars

Open **Race control** → **Cars** and click **New car**.

| Field | What it is for |
|---|---|
| **Name** | Required. How the car shows in race control, race views and results. |
| **Maker**, **Model** | Optional. The fields suggest the makers and models your cars already use, the models of the maker typed. Any other value can be typed. |
| **Scale** | Optional. The scale of the car, typed as `32` or `1:32` (1:1 to 1:1000) or picked from the list. Race views use it to scale speeds up to the real car's, unless the race profile sets a scale for every car. |
| **Class** | Optional, e.g. a racing class of your club. Suggested from the classes used. |
| **Image** | Optional. **Choose image** adds a picture of the car, as for driver photos; **Remove image** takes it off. The TV big screen shows it beside the driver's photo, and the winner screen with the drivers. |

Click **Save**. In a car's row, **Statistics** opens the car's statistics, **Edit** and **Delete** do what they say; a click elsewhere in the row edits the car too.

## Winner melodies

A driver and a saved team may each have a melody of their own. When they win, the race views play it on the winner screen instead of the fanfare, for at most 15 s.

1. Open the driver or team with **Edit**.
2. Under **Winner melody**, click **Choose melody** and choose an MP3, OGG or WAV file of at most 2 MiB. You can play it in the form.
3. Click **Save**.

**Remove melody** takes it off again.

A team without a melody gets the fanfare, not its starting driver's melody. Each display can switch own sounds off (see [Sound on a display](race-views.md#sound-on-a-display)).

## Export and import

Drivers and cars move between installations, each in a file of their own. Above the list:

- **Export (JSON with photos and melodies)** (drivers) or **Export (JSON)** (cars) saves all of them in one file, photos, images and melodies inside.
- **Export (CSV)** saves them as a table without photos, e.g. for a spreadsheet.
- **Import…** reads a JSON file exported by SlotPilot, as below.

To import:

1. Click **Import…** and choose the file.
2. Names that are there already are listed under **Already there** (case and extra spaces do not count). Choose **Skip** or **Replace** for each, or **Skip all** or **Replace all**.
3. For some drivers it may be open who they are. Choose for each: one of the drivers here, **A new driver** or **Skip**. **Import** waits until none is open.
4. Click **Import**. The page then says how many were new, replaced and skipped.

For drivers the birth date counts too:

| In the file and here | What it means |
|---|---|
| Same name, same birth date | The same driver. |
| Same name, two different birth dates | Two drivers: the one in the file is new. |
| Same name, the birth date missing on one side, or several drivers who fit | Open: you choose. |
| Same name, no birth date on either side | The same driver, if there is only one of the name. |

Replacing a driver from a file without a birth date, such as one of SlotPilot 0.1.0 or 0.2.0, keeps the one here.

The file also says who is a guest. A driver replaced from a file that does not say so, such as one of an earlier version, stays what they are here; a new one is a regular driver.

The drivers, cars and teams of a shared series come with its package, no file of their own needed. Those matched with ones of another club have the button **Release connection** in their form (see [A series at several tracks](series-at-several-tracks.md#if-somebody-was-matched-wrongly)).

To take drivers, cars and teams over from another race program, see [Data import](../operations/data-import.md).

> **Note:** Drivers files of SlotPilot versions before 0.1.0 are refused. Import such a file into SlotPilot 0.2.0 and export it again there.

## Putting drivers on the lanes

Before a run, race control puts drivers and cars on the lanes on the **Race** page, in setup, under **Drivers and cars**. Each lane has two boxes:

- **Driver**: a driver, or a saved team (the list has them under **Teams**, **Drivers** and **Guests**), or a [name you type](#typing-a-name). **– no driver –** leaves the lane empty.
- **Car**: the car on the lane, or **– no car –**.

The button **Team** at the end of a lane with a driver adds another driver (see [A team put together on a lane](#a-team-put-together-on-a-lane)). With less room it shows only its icon.

A lane may stay empty; how runs treat it is in [Setting up a run](practice-qualifying-race.md#setting-up-a-run).

A driver is on one lane only: chosen for another lane, they change places with the driver there. More drivers than lanes wait below them, and a race in heats lets them all drive (see [Choosing the drivers](practice-qualifying-race.md#choosing-the-drivers) and [Races in heats](heats.md)).

> **Note:** A driver who chose a car when signing up by QR code brings it along: choosing them for a lane that has no car yet puts their car on it.

![Drivers and cars on the Race page in setup, with a driver and a car on lanes 1, 3 and 4 and a team of two drivers on lane 2, the starting driver marked.](../images/race-control/drivers-cars-teams-lanes.png)

### Typing a name

Nobody has to be on the **Drivers** page before they drive. In the **Driver** box of a lane, under **Add a driver or team …** below the lanes and where you add a driver to a team on a lane:

1. Type the name, first name first. The list narrows to the drivers that match; its last entry is **Enter "…" as a guest**.
2. Choose that entry with the mouse, or with the arrow keys and **Enter**.

SlotPilot makes a driver marked as a guest and puts them there. The last word is the last name, and the short name is made from the name; change both later on the **Drivers** page.

Nothing is made while you only type: leaving the box goes back to the driver chosen before. So does **Esc**: with the list open, the first press closes the list and the second brings the driver back. **Enter** right after typing takes the first driver that matches.

If a driver has the name already (upper and lower case and extra spaces do not count), SlotPilot asks who it is:

- one of the drivers listed, with birth date and short name; or
- **Somebody else**: a new guest. You may give a **Birth date** to tell them apart (see [Drivers of the same name](#drivers-of-the-same-name)).

## Teams

A team drives one car on one lane, with several drivers taking turns.

- Every lap counts for the driver who completed it, in the results, the records and the statistics.
- The team takes the place in the result.

There are two kinds of team: [saved teams](#saved-teams), and [a team put together on a lane](#a-team-put-together-on-a-lane) just for tonight.

### Saved teams

Saved teams have statistics of their own and can race in a team series.

1. Open **Race control** → **Teams** and click **New team**.
2. Enter a **Name** and the **Short name (3 characters)** (filled in from the name as you type) and, if announcements should say the name differently, a **Spoken name**.
3. Under **Drivers**, add the drivers with **Add a driver …**, in the order they usually drive: the first starts. **Move up** and **Move down** change the order, **Take out of the team** removes one.
4. Add a **Winner melody** if you like.
5. Click **Save**.

In a team's row, **Statistics** opens the team's statistics, **Edit** and **Delete** do what they say; a click elsewhere in the row edits the team too.

To race, choose the team in the **Driver** box of a lane.

### A team put together on a lane

For a team just for tonight, put several drivers on one lane:

1. Choose the first driver in the lane's **Driver** box.
2. Click **Team** at the end of the lane and choose the next one under **Add a driver …**. Do the same for more.

The lane then lists its drivers in order, the first marked **starts**.

- **Let start** makes another driver the starting one.
- **Take off the lane** removes one.

Such a team is named after its drivers, with their initials as the short name.

### Driver changes in a run

While practice, a race or a mini race runs or is paused, race control changes drivers by hand:

1. In race control's standings, find the team lane's box **At the controller**.
2. Choose the driver who takes over.

In a race view, the button [**Driver change**](race-views.md#changing-the-driver-of-a-team) does the same.

The change counts from that moment, is announced ("Driver change: … takes over") and is kept in the result. In a race in heats it works the same in every heat. Qualifying has no driver changes. In practice you can also put other drivers on the lanes (see [Taking turns in practice](practice-qualifying-race.md#taking-turns-in-practice)).

The race profile's **Driver changes** tab can do more in races: planned changes, what happens at a change, and rules.

**Planned changes**:

- The service hands each team car to the next driver every so many minutes (**Change every (min)**), round again after the last.
- A **Warning (s)** before each change is announced, and race control and the race views count down to it.
- A change by hand starts the interval again.
- In a race in heats the interval counts in every heat from its start, and each heat begins with the team's starting driver.

**At a change**: what happens when a driver takes over.

| Choice | What happens |
|---|---|
| **Drive on, hand the controller over** | The default. |
| **At the pit (a planned change at the next pit stop)** | A planned change that is due is announced and made when the car's next pit stop ends. |
| **Lane briefly without power** | After every change the lane stays without power for **Without power (s)**. |

Rules:

- **Fewest changes**, **Longest at a stretch (min)** and **Least share per driver (%)**, each switched on with its **Limit**.
- **When broken** says what happens: **Only warn**, or a penalty (**Time penalty**, **Laps deducted**, **Stop and go** or **Disqualification**).
- A stint that is too long is flagged while the race runs. Too few changes and too small a share are flagged once the team's car has finished or the race is over.

More on the race profile: [Race profiles](race-profiles.md). On penalties: [Penalties and corrections](penalties-and-corrections.md).
