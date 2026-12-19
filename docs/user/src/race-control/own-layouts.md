# Own race views

Besides the designs that come with SlotPilot ([Race views and presets](race-views.md)), a club can put together race views of its own: **layouts**. A layout places blocks, small views such as the race clock, the standings or the lane cards, on a grid, with a variant for wide screens and, if you like, for tall screens and phones. A layout is an extension package; its format is described in [Layout format](../reference/layout-format.md).

> **Note:** This version shows a layout that is switched on as a race view: in the view chooser under **Own layouts**, its tile a sketch of where its blocks lie, and in the menu after the designs that come with SlotPilot. It has no editor for layouts yet; other programs can make and change them over the [API](../reference/api.md).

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

### Blocks of design

| Block | What it shows | Settings |
|---|---|---|
| `logo` | The logo of the display's theme, and the track's logo beside it. | `display` (the theme's logo, on), `track` (the track's logo, on) |

The start lights over the whole screen show on every display while they count down, but not over a layout that has the block `start-lights` in each of its variants: there they show in the block. If only some variants have it, the start lights over the whole screen show on all of them; switch **Start lights on the display** off when setting up the display to show them only in the block.
