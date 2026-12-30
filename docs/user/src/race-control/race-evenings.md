# Race evenings and tournaments

This page helps you run a whole race evening or a tournament as a plan of sections, one after the other, and see an overview of the evening per driver.

A race evening runs sections from a template: practice, qualifying and races of any format, each under a race profile of its own. SlotPilot sets up each section for you. Race control still starts each one and may skip, repeat or finish early.

Race evenings are on the **Race evenings** page (**Public** → **Competitions** → **Race evenings**). Everyone can see them; race control makes templates and runs evenings.

1. [Make a template](#making-a-template) once: the plan of the evening.
2. [Begin an evening](#beginning-an-evening) from it on the **Race** page.
3. [Run it section by section](#during-the-evening). After the last one it closes by itself.
4. Look at [the overview](#the-overview) per driver, print it or export it.

## Making a template

A template is the plan of an evening. Make it once and use it for every evening of that kind.

1. Open **Public** → **Competitions** → **Race evenings** and click **New template**.
2. Enter the **Name**.
3. For each section, choose the **Kind** (**Practice**, **Qualifying** or **Race**) and the **Race profile**. Click **Add section** for the next one.
4. Put the sections in order with **Move up** and **Move down**; **Remove section** takes one out.
5. Click **Save**.

- An evening has 1 to 40 sections. They are driven in the order of the template, each under its race profile.
- A race right after a qualifying of the evening starts in the order of that qualifying.
- A race section may use any race format of its race profile: laps, time, heats and final, everyone on every lane, a knock-out race, a tournament bracket or a consistency race.
- An evening may have several races.

**Change template** and **Delete template** change or delete a template later. Evenings begun from it stay as they were begun.

![The template editor of a race evening with three sections, practice, qualifying and race, each with its race profile, and the buttons to move or remove a section.](../images/race-control/race-evenings-template.png)

## Tournaments

A tournament is an evening whose plan leads to one deciding race. For example:

1. **Practice** under a practice profile;
2. **Qualifying**, which sets the start order;
3. **Race** under a profile with a **Tournament bracket**, **Heats and final** or a knock-out race.

See [Races in heats](heats.md) and [Tournament brackets](brackets.md) for races with more drivers than lanes and [Race formats](race-formats.md#knock-out-races) for knock-out races.

## Beginning an evening

1. Open **Public** → **Race** and make sure nothing runs.
2. Choose the drivers in setup (see [Practice, qualifying and race](practice-qualifying-race.md)). They drive every section.
3. Under **Begin race evening**, choose the **Template**, and enter a name under **Name (else the template’s)** if you like.
4. Click **Begin**.

Only one evening is open at a time. If there is no template yet, the **Race** page links to the **Race evenings** page to make one.

## During the evening

In setup, the **Race** page shows the evening and its next section below the choices of the race. During a run and after it, they stand beside the standings.

Click **Plan** there to see every section: **to drive**, **under way**, **driven** or **skipped**.

1. SlotPilot sets up the next section in setup: what runs and the race profile, and the start order **by qualifying** for a race after a qualifying of the evening.
2. Check the drivers. You can add or remove drivers before each section.
3. Click **Start**. Run the section as any run.
4. When the section is over and its result is saved, it is **driven**. Click **Set up next**, and the next section is set up.

While an evening is open, the race views show its plan and what comes next while race control is in setup, in place of the slide show. Each display can switch this off with its winner screen. See [The winner screen](race-views.md#the-winner-screen).

> **Note:** Race control may still choose something else in setup. A run counts for the section if it is of the section's kind; a mini race never counts.

![The Race page in setup with the evening below the choices of the race and its plan open: the practice driven, the qualifying next and the race still to drive, with Finish evening below.](../images/race-control/race-evenings-plan.png)

### Skipping, repeating and finishing

Beside each section of the plan:

- **Skip**: leaves out a section still to drive, or a driven section you began to repeat.
- **Repeat**: drives a driven or skipped section again. The old result counts until the new one is saved.

When every section is driven and you leave the last result with **Set up next**, the evening closes by itself.

To end it earlier, click **Finish evening**. SlotPilot asks first and names the sections still missing. This does not work while a run of the evening is under way.

## After a crash or on another day

An evening is kept in the database.

- After a crash of the service, the run recovered still counts for its section (see [After a crash](practice-qualifying-race.md#after-a-crash)), and the next section is set up again.
- An evening also goes on after midnight or on another day, until its last section is driven or you finish it.

## The overview

Open **Public** → **Competitions** → **Race evenings** and click an evening in the list (or **Show evening** beside it). Its **Overview** has a row per driver or team:

- **Place**: the place in the final race, the last race of the evening not skipped. Until it is driven, the places are those of the last race driven so far.
- **A column per section**: the place and best time of a qualifying, the best lap of a practice, the place of a race. "–" means not driven in that section, "DSQ" disqualified.
- **Pole**: the first of the qualifying before the final race who was not disqualified.
- **Best lap**: the fastest lap of the evening over every section, practice included, marked as the fastest lap of the evening.

The rows go by place, then best lap, then name. The **Plan** shows the sections with their status.

The other way round, a result that counts for a section names the evening at its top, **Part of race evening**, with a link back to the overview (see [A result](results-and-analysis.md#a-result)).

**Print / PDF**, **JSON**, **CSV** and **Certificates** print and export the overview:

- The overview prints light on white paper, also from the dark colour scheme, with the [logo for printouts](results-and-analysis.md#logo-for-printouts) at the top right; a theme does not print. The logo shows only on paper.
- The JSON follows the schema `schemas/slotpilot.evening.v1.schema.json` in SlotPilot's source.
- Certificates show the place and can name the pole and the fastest lap, places 1–3 ticked at first (see [Records, statistics and certificates](records-statistics-certificates.md)).

**Delete evening** deletes the evening; the results of its runs stay. If it is a round of a series, the round goes too, and its results no longer count for the series.

![The overview of a finished race evening: a row per driver with the place, the best lap and a column per section, the pole marked under the winner's name, and the plan below.](../images/race-control/race-evenings-overview.png)

## Evenings and series

A race evening of a [race series](series.md) is one of its rounds.

- The evening's runs do not go to the series one by one.
- Once the final race is decided (its result saved, or the evening finished early), the final race and the qualifying before it go to the evening's round together.
- After a repeat, the new results replace the earlier ones in that round.
