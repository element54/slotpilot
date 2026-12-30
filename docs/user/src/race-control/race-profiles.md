# Race profiles

This page gives you an overview of race profiles: what they hold, how you manage them, and which tab of the editor sets what. The pages on racing explain each setting in detail.

- [Managing race profiles](#managing-race-profiles): the list and the editor.
- [The tabs of the editor](#the-tabs-of-the-editor): what each tab sets, and where it is explained.
- [General](#general) and [Defaults of a new race profile](#defaults-of-a-new-race-profile).

## What a race profile is

A race profile holds the rules your runs are driven under:

- what kind of race, and how long;
- fuel and tires, and rain;
- start lights and penalties;
- races with more drivers than lanes;
- driver changes in teams.

It holds nothing about the track: that is in the [track profile](track-profiles.md).

One race profile covers all kinds of run: its practice and qualifying settings apply when race control runs a practice or qualifying under it.

Where race profiles are used:

- Race control chooses the race profile on the **Race** page under **Race profile**, in setup, beside the **Kind** of run (**Practice**, **Qualifying**, **Race**). There it may change the laps or the duration for the next runs, without changing the profile (see [Changing the length](practice-qualifying-race.md#changing-the-length)), so one race profile per kind of race is enough.
- The sections of a race evening each name a race profile (see [Race evenings and tournaments](race-evenings.md)).
- A **Mini race** needs no race profile: it is set up in a few fields right there (see [Practice, qualifying and race](practice-qualifying-race.md)).

A fresh installation has the race profiles **10 laps**, **50 laps** and **5 minutes** (see [Your first race with the simulator](../getting-started/first-race.md#the-default-profiles)).

> **Note:** Race profiles are JSON files in the folder `races` of the [data folder](../operations/installation.md#where-the-data-is), one file per profile. The JSON Schema `schemas/slotpilot.race.v1.schema.json` in SlotPilot's source describes them. You can edit them by hand too; click **Reload profiles** on the **Race** page afterwards.

## Managing race profiles

Race control and administrators edit race profiles under **Race control** → **Race profiles**. The list shows each profile's **Name**, **File** and a summary of its **Race**, e.g. "Lap race · 10 laps".

- **New race profile** opens the editor with the defaults below.
- **Edit** opens a profile in the editor; so does a click on its row.
- **Copy** opens a copy named "… (copy)", which you save as a new profile.
- **Delete** removes a profile.
- **Download** saves a profile as a JSON file, to share it with another club.
- **Import files…** takes one or more such files (see below).

To import:

1. Click **Import files…** and choose the files.
2. A profile with the same file name or the same name as one already there is listed under **Already there**. Choose **Skip** or **Replace** for each, or **Skip all** or **Replace all**.
3. Click **Import**.

Click **Save** in the editor to keep your changes; the editor lists what has to be fixed first. Changes apply at once before the start; during a run, once race control is back in setup.

![The race profile editor on the Race tab of the time race 5 minutes, with the race type, the duration, the ranking, At time end, and what happens on a pause.](../images/race-control/race-profile-race.png)

## The tabs of the editor

| Tab | What you set there | Details |
|---|---|---|
| **General** | **Name**, **Scale of every car**, **Notice of bouncing sensors**, **Start only when all are ready**. | [below](#general) |
| **Race** | **Race type** (**Lap race**, **Time race**, **Knock-out race**), **Laps** or **Duration (min)**, **Ranking** (by distance or a consistency race), **At time end** of a time race (finish the lap or the [metre lap](practice-qualifying-race.md#the-metre-lap)), **Finish**, a **Pursuit start** with its order and largest gap, switching a lane off once its driver has finished, and what happens **On pause**. | [Races](practice-qualifying-race.md#races), [Pursuit start](race-formats.md#pursuit-start) |
| **Practice & qualifying** | Practice: **Ranking** (**Best lap** or **Most laps**) and an optional time limit. Qualifying: **Length per participant** in minutes or laps, and the **Format**: **In groups, everyone once**, **In groups, everyone on every lane** or **One at a time on the same lane**. | [Practice](practice-qualifying-race.md#practice), [Qualifying](practice-qualifying-race.md#qualifying) |
| **Heats** | **More drivers than lanes**: **One driver per lane**, **Everyone on every lane**, **Heats and final** or **Tournament bracket**, with the lane changes, groups and finalists; a final as a knock-out race. | [Races in heats](heats.md#formats), [Tournament brackets](brackets.md) |
| **Fuel, tires & pits** | Fuel and tire wear side by side (use per lap, reminders, warning level, refuelling and tire change, what happens when empty or worn, taking them to the next heat), consumption by driving style, and limits on pit stops. | [Fuel and pit stops](fuel-and-pit-stops.md) |
| **Rain** | Rain at random or called by race control, the warning before it, and tires in the rain: the change time and the penalty for the wrong tires, with and without tire wear. | [Rain](fuel-and-pit-stops.md#rain) |
| **Start lights** | Whether start lights are used, the start mode before races and heats, before qualifying runs and before resuming, track power during the countdown, and what a false start does. Below each start mode it names the start lights at the track that show it and those that stay dark. | [Start lights and false starts](start-lights.md) |
| **Penalties** | How a stop and go is served, the **Penalty catalog** race control picks from, and **Automatic penalties** for a false start and for pressing the lane's own chaos button. | [Penalty settings](penalties-and-corrections.md#penalty-settings) |
| **Driver changes** | For teams: **Planned changes** every so many minutes with a warning, what happens **At a change**, and rules for the fewest changes, the longest stint and the least share per driver. | [Drivers, cars and teams](drivers-cars-teams.md#driver-changes-in-a-run) |

> **Note:** Some choices hide others that do not apply:
>
> - a **Knock-out race** is offered only with **One driver per lane**;
> - the **Ranking** does not apply to knock-out races and tournament brackets;
> - a **Pursuit start** is offered only for a **Lap race** with **One driver per lane**, ranked by distance;
> - with rain on, the change time of the tires is in the **Rain** tab, and how fast rain tires wear on a dry track shows with tire wear.

## General

| Setting | What it does | Default |
|---|---|---|
| **Name** | The name in lists, race control and results. | – |
| **Scale of every car** | The scale (1:n, e.g. `1:32` or `32`) that speeds are scaled up with for every car. Empty: each car's own scale, as entered on the **Cars** page. | empty |
| **Notice of bouncing sensors** | Tells race control, and the event log, when passes of a lane are rejected as too fast too often. The limits are in the [track profile](track-profiles.md#general). | on |
| **Start only when all are ready** | On a track with [ready buttons](track-profiles.md#ready-buttons): the start buttons start a race, and each heat of a race in heats, only once every lane with a driver is ready. Race control may start anyway after a question. Off: the ready buttons only show who is ready. See [Ready to start](practice-qualifying-race.md#ready-to-start). | off |

## Defaults of a new race profile

**New race profile** starts with these settings:

| Tab | Defaults |
|---|---|
| **Race** | A **Lap race** over 10 laps (5 minutes when you switch to a **Time race**). Ranked by distance, **Everyone completes their own distance**; at the end of a time race, **Finish the lap under way**. No pursuit start. No lane switched off at the finish. On pause the running lap **continues** and the clock in a time race **runs on**. |
| **Practice & qualifying** | Practice ranked by **Best lap** without a time limit. Qualifying for 2 minutes, **In groups, everyone once**. |
| **Heats** | **One driver per lane**. |
| **Fuel, tires & pits** | Fuel on, 2.5 % per lap, reminders at 20, 10 and 5 %. Tire wear, driving style and pit stop limits off. |
| **Rain** | Off. |
| **Start lights** | On: **Five-light start** before every race and heat and every qualifying run, **None (at once)** before resuming. Track power on during the countdown. A false start calls the start off. |
| **Penalties** | An empty catalog; no automatic penalties. |
| **Driver changes** | No planned changes. At a change the drivers **Drive on, hand the controller over**. No rules. |
