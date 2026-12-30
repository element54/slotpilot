# Race days and tournaments

This page helps you run a whole race day or a tournament as a plan of sections, one after the other, and see an overview of the day per driver.

A race day has a date, a track, drivers and a plan: practice, qualifying and races of any format, each under a race profile of its own. It belongs to a [race series](series.md) or stands on its own. SlotPilot sets up each section for you. Race control still starts each one and may skip, repeat or finish early.

Race days are under **Public** → **Competitions** → **Series & race days**, in the tab **Dates**: the one under way first, then the next ones by date, below them those driven or cancelled. Everyone can see them; race control plans and drives them.

1. [Plan the day](#planning-a-race-day), or the days of a whole [series](series.md) at once.
2. Click [**Drive**](#beginning-a-race-day), say who is there and begin.
3. [Run it section by section](#during-the-race-day): one button leads from each to the next, and after the last one closes the day.
4. Look at [the overview](#the-overview) per driver, print it or export it.

## Plans

A plan says what is driven in which order. The tab **Plans** of **Series & race days** keeps those you use again.

1. Click **New plan** and enter the **Name**.
2. For each section, choose the **Kind** (**Practice**, **Qualifying** or **Race**) and the **Race profile**. Click **Add section** for the next one.
3. Put the sections in order with **Move up** and **Move down**; **Remove section** takes one out.
4. Click **Save**.

- A plan has 1 to 40 sections. They are driven in this order, each under its race profile.
- A race right after a qualifying of the day starts in the order of that qualifying.
- With more drivers than lanes, the drivers of a practice section [take turns on the lanes](practice-qualifying-race.md#taking-turns-in-practice), and those of a qualifying section drive [in groups or one after another](practice-qualifying-race.md#qualifying).
- A race section may use any race format of its race profile: laps, time, heats and final, everyone on every lane, a knock-out race, a tournament bracket or a consistency race.
- A race day may have several races.

> **Note:** Series and race days take a copy with **Take over a stored plan**. Changing or deleting a stored plan changes none of them.

![The form of a plan with three sections, practice, qualifying and race, each with its race profile, and the buttons to move or remove a section.](../images/race-control/race-evenings-template.png)

## Planning a race day

A race day of its own:

1. In the tab **Dates**, click **New race day**.
2. Enter the **Name**, the **Date** and the **Track**. With **Chosen when it begins** the track stays open until then.
3. Enter the **Drivers** and the **Plan**. Both can wait until the day begins.
4. Click **Save**.

Choose a **Series** to make it a race day of that series. It then has the drivers and the plan of the series, unless you tick **Other drivers than the series** or **Another plan than the series**. The days of a series are quicker to plan [all at once](series.md#making-a-series).

The buttons of a row show, change, cancel or delete a race day. A cancelled one stays in the list and in its series and counts for nobody; **Let it take place** brings it back. A deleted one leaves the table of its series too; the results of its runs stay saved.

## Tournaments

A tournament is a race day whose plan leads to one deciding race. For example:

1. **Practice** under a practice profile;
2. **Qualifying**, which sets the start order;
3. **Race** under a profile with a **Tournament bracket**, **Heats and final** or a knock-out race.

See [Races in heats](heats.md) and [Tournament brackets](brackets.md) for races with more drivers than lanes and [Race formats](race-formats.md#knock-out-races) for knock-out races.

## Beginning a race day

1. Click **Drive** beside the race day.
2. Under **Who is there?**, untick who is missing. Add club drivers and guests who drive today only.
3. Check the **Track** and the **Plan**. What does not fit is said right there, e.g. a race without heats with more drivers than lanes.
4. Click **Begin race day**. The **Race** page opens with the first section set up.

What you change here holds for this race day only: the next one of the series begins with all its regular drivers again. Only one race day is under way at a time.

In setup, the **Race** page names the race day planned next, with **Drive** beside it.

For a day nobody planned, click **Drive without a date**, there or in the tab **Dates**. It begins with who is in setup right now and with the first stored plan. Without a **Name** it is called as its plan.

## During the race day

In setup, the **Race** page shows the race day below the choices of the race. During a run and after it, it stands beside the standings: what is driven now or comes next, and under **Plan** every section with **to drive**, **under way**, **driven** or **skipped**.

1. SlotPilot sets up the next section in setup: what runs and the race profile, and the start order **by qualifying** for a race after a qualifying of the race day.
2. Check the drivers. You can add or remove drivers before each section.
3. Click **Start**. Run the section as any run.
4. When the section is over and its result is saved, it is **driven**. One button now names the next step, e.g. **Next: Qualifying**. Click it, and that section is set up. Nothing starts by itself.
5. After the last section the button is **Finish race day**. It closes the day and shows its page with [the overview](#the-overview) and, in a series, the table.

Before you go on, you can still give [penalties and corrections](penalties-and-corrections.md) to the section just driven.

The button is on the **Race** page and, logged in as race control, in the [race views](race-views.md), so a whole race day can be run from a tablet at the track. Everything else about the day, such as skipping a section, is on the **Race** page.

While a race day is open, the race views show its plan and what comes next while race control is in setup, in place of the slide show. Each display can switch this off with its winner screen. See [The winner screen](race-views.md#the-winner-screen).

> **Note:** Race control may still choose something else in setup. A run counts for the section if it is of the section's kind; a mini race never counts. After a run that did not count, the button leads back to the section that is next. If you choose another track than that of the race day, the **Race** page says so.

![The Race page in setup with the race day below the choices of the race and its plan open: the practice driven, the qualifying next and the race still to drive, with Finish early below.](../images/race-control/race-evenings-plan.png)

### Skipping, repeating and finishing

Beside each section of the plan:

- **Skip**: leaves out a section still to drive, or a driven section you began to repeat.
- **Repeat**: drives a driven or skipped section again. The old result counts until the new one is saved.

**Open again** in the tab **Dates** opens a closed race day, to repeat sections. On its page, the repeat button beside a section opens it and sets up that section.

To end it earlier, click **Finish early**. SlotPilot asks first and names the sections still missing. This does not work while a run of the race day is under way. A day closed before its race was driven has **No result** beside its name in the list.

## After a crash or on another day

A race day is kept in the database.

- After a crash of the service, the run recovered still counts for its section (see [After a crash](practice-qualifying-race.md#after-a-crash)), and the next section is set up again.
- A race day also goes on after midnight or on another day, until its last section is driven or you finish it.

## The overview

Open **Public** → **Competitions** → **Series & race days** and click a race day in the list (or **Show race day** beside it). Its **Overview** has a row per driver or team:

- **Place**: the place in the final race, the last race of the race day not skipped. Until it is driven, the places are those of the last race driven so far.
- **A column per section**: the place and best time of a qualifying, the best lap of a practice, the place of a race. "–" means not driven in that section, "DSQ" disqualified.
- **Pole**: the first of the qualifying before the final race who was not disqualified.
- **Best lap**: the fastest lap of the race day over every section, practice included, marked as the fastest lap of the race day.

The rows go by place, then best lap, then name. The **Plan** shows the sections with their status.

The other way round, a result that counts for a section names the race day at its top, **Part of race day**, with a link back to the overview (see [A result](results-and-analysis.md#a-result)).

**Print / PDF**, **JSON**, **CSV** and **Certificates** print and export the overview:

- The overview prints light on white paper, also from the dark colour scheme, with the [logo for printouts](results-and-analysis.md#logo-for-printouts) at the top right; a theme does not print. The logo shows only on paper.
- The JSON follows the schema `schemas/slotpilot.evening.v1.schema.json` in SlotPilot's source.
- Certificates show the place and can name the pole and the fastest lap, places 1–3 ticked at first (see [Records, statistics and certificates](records-statistics-certificates.md)).

**Delete race day** deletes the race day; the results of its runs stay. One of a series leaves its table too, and its results no longer count for the series.

![The overview of a finished race day: a row per driver with the place, the best lap and a column per section, the pole marked under the winner's name, and the plan below.](../images/race-control/race-evenings-overview.png)

## Race days and series

- The runs of a race day do not go to its [series](series.md) one by one.
- Once the final race is decided (its result saved, or the race day finished early), the final race and the qualifying before it count for the series together.
- After a repeat, the new results replace the earlier ones.
