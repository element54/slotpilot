# Own race views

Besides the designs that come with SlotPilot ([Race views and presets](race-views.md)), a club can put together race views of its own: **layouts**. A layout places blocks, small views such as the race clock, the standings or the lane cards, on a grid, with a variant for wide screens and, if you like, for tall screens and phones. A layout is an extension package; its format is described in [Layout format](../reference/layout-format.md).

> **Note:** This version shows a layout that is switched on as a race view: in the view chooser under **Own layouts**, its tile a sketch of where its blocks lie, and in the menu after the designs that come with SlotPilot. Administrators list, preview, make, copy, switch on and off, export and delete layouts on the **Layouts** tab of the extensions page ([Layouts](../operations/themes-and-extensions.md#layouts)). This version has no editor for layouts yet; other programs can change them over the [API](../reference/api.md).

## The blocks

Each block fills the rectangle of cells the layout gives it and sizes its content to it. The blocks that show lanes show those the display shows. A block's settings are written in the layout's `settings`, all of them `true` or `false`; one that is left out has the default given here.

### Blocks of the race

| Block | What it shows | Settings |
|---|---|---|
| `clock` | The race clock: the time left when the run has a time limit, otherwise the time driven so far, with what it counts above it and a bar of the time done below it. | `caption` (what it counts, on), `progress` (the bar, on) |
| `laps` | The lap counter: the leader's laps, in a race over laps with the laps to drive, e.g. `12 / 40`. | `caption` (on), `to_go` (the laps still to go in a race over laps, off) |
| `standings` | The standings as a list, leader first: place, the lane's colour, the driver, then laps, last lap, best lap and, in a race, the gap. Best laps are coloured as on the lane cards; a driver who has finished, or a knock-out race's mark, shows in the place of the gap. | `laps`, `last`, `best`, `gap` (each column, all on) |
| `lane-cards` | The cards of the TV big screen, one per lane. | `pictures` (photo of the driver and image of the car), `tiles` (best lap and gap, with penalties and pit stops), `gauges` (tank and tires), all on |
| `start-lights` | The start lights of the start mode, as large as the block, and below them the start marks of the lanes: false start, the countdown to a lane's own green in a pursuit race, the reaction time. | `dark` (show the lights while nothing is lit, on), `marks` (the lanes' start marks, on) |
| `status` | The race's state as on the TV big screen: ready, running, paused, a chaos switch on, the finish once the first driver has it, over. | none |
| `header`, `footer` | The head and the foot of the TV big screen: the logos, the session, the weather, the state and the clock; the fastest lap, the newest race event and the track. | none |

### Blocks of times and analysis

| Block | What it shows | Settings |
|---|---|---|
| `last-laps` | The latest laps of each lane, newest first, the newest bold, marked as in the driver cockpit: the fastest lap of all lanes, the driver's own best, a lap far slower than it. A narrow block shows fewer laps rather than tiny ones; at most six. | `marks` (the marks, on) |
| `best-laps` | The best lap of each lane, fastest first, with its place among all lanes and the gap to the fastest lap. | `gap` (on) |
| `lap-chart` | The lap times of each lane over the laps, a line per lane in its colour, as on the analysis page. It shows the laps since the display shows it, at most the latest 50, and starts again with a new run. | `axes` (the times and laps at the edges, on) |
| `sectors` | In practice and qualifying, on a track with timing points: the sector times of each lane's lap under way, those not yet driven of the lap before faded, and below them those of the driver's best lap. A sector as fast as the best of all best laps shows in the fastest lap's colour, one as fast as the driver's own best lap in the personal best's. | `best` (the best lap's sectors, on) |
| `ghost` | The ghost bar of each lane, as in the driver cockpit: the reference lap against the lap under way, in practice and qualifying. Switch **Ghost lap** on when setting up the display; a layout with this block offers it. | none |
| `best-notice` | A new track record or fastest lap, large, for ten seconds; in between the fastest lap of the run. | `personal` (personal bests too, off), `fastest` (the fastest lap in between, on) |

### Blocks of the kinds of race

| Block | What it shows | Settings |
|---|---|---|
| `fuel` | The tank of each lane, the pit stops and, below, how many laps it lasts and where to refuel, as the driver cockpit says it. | `hint` (laps left and where to refuel, on), `pits` (on) |
| `tires` | The tires of each lane, and above them the rain or a change of weather coming. | `weather` (on) |
| `heat-plan` | The heats of a race in heats with their drivers on their lanes and where each stands; the heat under way or next stands out. | `driven` (the heats driven, on) |
| `bracket` | The tournament bracket, as on the display **Tournament bracket**. It needs a large block to be read. | none |
| `evening` | Where the race evening stands: what comes next, then every section and whether it is driven. | `next` (what comes next, on), `done` (the sections driven, on) |
| `series` | The table of the race series chosen for the race in setup: place, driver or team, points, at most ten lines; on a display of only some lanes, their drivers stand out and keep their line. | `title` (the series' name and round above the table, on) |

Blocks that have nothing to show now, such as the tank in a race without fuel or the series when the race counts for none, say so in their field.

### Blocks of design

| Block | What it shows | Settings |
|---|---|---|
| `logo` | The logo of the display's theme, and the track's logo beside it. | `display` (the theme's logo, on), `track` (the track's logo, on) |

The start lights over the whole screen show on every display while they count down, but not over a layout that has the block `start-lights` in each of its variants: there they show in the block. If only some variants have it, the start lights over the whole screen show on all of them; switch **Start lights on the display** off when setting up the display to show them only in the block.
