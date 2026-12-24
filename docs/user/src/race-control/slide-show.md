# Slide show

This page helps you set up the slide show that the race views show between races.

While race control is in setup and nothing is under way, the race views show a slide show after a minute: records, the latest races, series tables, highlights, fun facts, your own images and the guest sign-up. It goes the moment the start lights begin.

When it does not show:

- A winner screen stays until race control is back in setup.
- While a race evening is open, its plan stays on the displays instead.
- The phone, the chaos button, the bracket and layouts with a chaos button have no slide show.
- Each other display can switch it off with **Slide show while idle** (see [Display settings](race-views.md#display-settings)).

## Setting it up

Race control sets it up on **Race control** → **Slide show**:

![The Slide show page with the slides ticked and their order buttons, the two times and Save, and below two own images and Add image.](../images/race-control/race-views-slideshow.png)

1. Tick the slides to show, and put them in order with the arrows (**Earlier**, **Later**):
   - **Records of the track**: the track record and the best lap per lane;
   - **The last three races**: each with its podium and the fastest lap;
   - **The table of each open series**: a slide per series;
   - **Highlights of the statistics**: most wins and most podiums this year, most laps and the most consistent driver this month;
   - **Fun facts (another one each round)**: something curious from your results and laps, see [below](#fun-facts);
   - **Own images**: a slide per image;
   - **QR codes of the sign-up (only while it is open)**: the two QR codes of the [guest sign-up](guest-sign-up.md).
2. Set the times (see below) and click **Save**.

| Setting | What it does | Default |
|---|---|---|
| **Each slide for (seconds)** | How long each slide shows, 3 to 300 s. | 10 |
| **Begin after (seconds idle)** | How long the views wait in setup before the slide show begins, 0 to 3600 s. | 60 |

All slides are on by default. A slide without anything to show is left out. Displays take changes at the end of their round of slides.

## Fun facts

Each round of the slide show has another fun fact, and none comes again until all of the day had their turn. Every day has its own order, and all displays show the same fact at a time.

![The slide show on the TV big screen with a fun fact: how far all cars together have driven, as far as so many marathons, and how far that is at the size of the originals.](../images/race-control/race-views-fun-fact.png)

SlotPilot finds them in the [results](results-and-analysis.md) and the [lap log](lap-log.md), also in those you [imported](../operations/data-import.md) from another race program:

- **Distances**: how far all cars or a driver have driven, compared with a marathon, the Nürburgring Nordschleife, the way around the Earth and others, and how far that is at the size of the originals;
- **Milestones and anniversaries**: the 100th race, the 10,000th lap, just reached or soon to come; a race day or a driver's first race on this day years ago;
- **Records of another kind**: the day with the most laps, the biggest field, the longest winning streak, the most laps of a driver in a day, the closest finish;
- **Drivers**: lasting rivals, who is hard to beat, a favourite lane, the biggest step forward of the month, a comeback after a long break, who was there most often, drivers with the same best lap to the thousandth;
- **The track**: the lane that wins most, the most driven lane, how long all laps take one after the other, the busiest day of the week, the speed at the size of the originals, what happens in 60 seconds;
- **Laps**: when lap 10,000 or 100,000 was driven, the busiest minute, the longest drive without a break.

When a fact, or the slide, does not appear:

- Each kind waits until there is enough to tell, such as 1,000 laps for the distance or ten races of two drivers against each other. On a new installation the slide is left out until the first fact fits.
- Distances and speeds need the length of the lanes in the [track profile](track-profiles.md). What is told at the size of the originals needs a scale, and only one: the cars and race profiles that have a scale must all have the same.
- What an imported result does not know, such as the lanes or the time of day, is not guessed.
- Races on the simulator and results from another installation do not count.
- Whoever is not known, or goes by a name like "Guest 2", is never named. Nobody is shown up either: no fact is about who was last or got the most penalties.

## Own images

Under **Own images**, click **Add image** to add a club logo, sponsors or dates: a JPEG, PNG, WebP, HEIC or SVG file of at most 25 MiB, prepared as a driver's photo is (see [Photos](drivers-cars-teams.md#photos)).

- Each image is a slide of its own, in the order added.
- Remove one with its delete button.
- There can be at most 50, and they are part of the [backup](../operations/backup-and-restore.md).
