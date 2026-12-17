# Race profiles

This page gives you an overview of race profiles: what they hold, how you manage them, and which tab of the editor sets what. The pages on racing explain each setting in detail.

## What a race profile is

A race profile holds the rules your runs are driven under, and nothing about the track (that is in the [track profile](track-profiles.md)): what kind of race, how long, fuel and tires, rain, start lights, penalties, races with more drivers than lanes, and driver changes in teams. One race profile covers all kinds of run: its practice and qualifying settings apply when race control runs a practice or qualifying under it.

Race control chooses the race profile on the **Race** page under **Race profile**, in setup, beside the **Kind** of run (**Practice**, **Qualifying**, **Race**). A **Mini race** needs no race profile: it is set up in a few fields right there (see [Practice, qualifying and race](practice-qualifying-race.md)). The sections of a race evening each name a race profile (see [Race evenings and tournaments](race-evenings.md)).

A fresh installation has the race profiles **10 laps**, **50 laps** and **5 minutes** (see [Your first race with the simulator](../getting-started/first-race.md#the-default-profiles)).

Race profiles are JSON files in the folder `races` of the [data folder](../operations/installation.md#where-the-data-is), one file per profile, described by the JSON Schema `schemas/slotpilot.race.v1.schema.json` in SlotPilot's source. You can edit them by hand too; click **Reload profiles** on the **Race** page afterwards.

## Managing race profiles

Race control and administrators edit race profiles under **Race control** → **Race profiles**. The list shows each profile's **Name**, **File** and a summary of its **Race**, e.g. "Lap race · 10 laps".

- **New race profile** opens the editor with the defaults below.
- **Edit** opens a profile in the editor.
- **Copy** opens a copy named "… (copy)", which you save as a new profile.
- **Delete** removes a profile.
- **Download** saves a profile as a JSON file, to share it with another club.
- **Import files…** takes one or more such files. A profile with the same file name or the same name as one already there is listed under **Already there**: choose **Skip** or **Replace** for each, or **Skip all** or **Replace all**, then click **Import**.

Changes apply at once before the start; during a run, once race control is back in setup. Click **Save** in the editor to keep them; the editor lists what has to be fixed first.

![The race profile editor on the Race tab of a lap race, with the race type, the laps, the ranking, the finish and what happens on a pause.](../images/race-control/race-profile-race.png)

## The tabs of the editor

| Tab | What you set there | Details |
|---|---|---|
| **General** | **Name**, **Scale of every car**, **Notice of bouncing sensors**. | [below](#general) |
| **Race** | **Race type** (**Lap race**, **Time race**, **Knock-out race**), **Laps** or **Duration (min)**, **Ranking** (by distance or a consistency race), **Finish**, switching a lane off once its driver has finished, and what happens **On pause**. | [Races](practice-qualifying-race.md#races) |
| **Practice & qualifying** | Practice: **Ranking** (**Best lap** or **Most laps**) and an optional time limit. Qualifying: **Length per participant** in minutes or laps, and the **Format**: **Everyone at once** or **One at a time** on one lane. | [Practice](practice-qualifying-race.md#practice), [Qualifying](practice-qualifying-race.md#qualifying) |
| **Heats** | **More drivers than lanes**: **One driver per lane**, **Everyone on every lane**, **Heats and final** or **Tournament bracket**, with the lane changes, groups and finalists; a final as a knock-out race. | [Heats and series](heats-and-series.md#formats) |
| **Fuel, tires & pits** | Fuel and tire wear side by side (use per lap, reminders, warning level, refuelling and tire change, what happens when empty or worn, taking them to the next heat), consumption by driving style, and limits on pit stops. | [Fuel and pit stops](fuel-and-pit-stops.md) |
| **Rain** | Rain at random or called by race control, the warning before it, and tires in the rain. | [Rain](fuel-and-pit-stops.md#rain) |
| **Start lights** | Whether start lights are used before races and heats, before qualifying runs and before resuming, track power during the countdown, and what a false start does. | [Start lights and false starts](practice-qualifying-race.md#start-lights-and-false-starts) |
| **Penalties** | How a stop and go is served, the **Penalty catalog** race control picks from, and **Automatic penalties** for a false start and for pressing the lane's own chaos button. | [Penalty settings](penalties-and-corrections.md#penalty-settings) |
| **Driver changes** | For teams: **Planned changes** every so many minutes with a warning, what happens **At a change**, and rules for the fewest changes, the longest stint and the least share per driver. | [Drivers, cars and teams](drivers-cars-teams.md#driver-changes-in-a-run) |

Some choices hide others that do not apply: a **Knock-out race** is offered only with **One driver per lane**, the **Ranking** does not apply to knock-out races and tournament brackets, and tires in the rain need tire wear.

## General

| Setting | What it does | Default |
|---|---|---|
| **Name** | The name in lists, race control and results. | – |
| **Scale of every car** | The scale (1:n, e.g. `1:32` or `32`) that speeds are scaled up with for every car. Empty: each car's own scale, as entered on the **Cars** page. | empty |
| **Notice of bouncing sensors** | Tells race control, and the event log, when passes of a lane are rejected as too fast too often. The limits are in the [track profile](track-profiles.md#general). | on |

## Defaults of a new race profile

**New race profile** starts with these settings:

- **Race**: a **Lap race** over 10 laps (5 minutes when you switch to a **Time race**), ranked by distance, **Everyone completes their own distance**; no lane switched off at the finish; on pause the running lap **continues** and the clock in a time race **runs on**.
- **Practice & qualifying**: practice ranked by **Best lap** without a time limit; qualifying for 2 minutes, **Everyone at once**.
- **Heats**: **One driver per lane**.
- **Fuel, tires & pits**: fuel on, 2.5 % per lap, reminders at 20, 10 and 5 %; tire wear, driving style and pit stop limits off.
- **Rain**: off.
- **Start lights**: on, before every race and heat and every qualifying run, not before resuming; track power on during the countdown; a false start calls the start off.
- **Penalties**: an empty catalog; no automatic penalties.
- **Driver changes**: no planned changes; at a change the drivers **Drive on, hand the controller over**; no rules.
