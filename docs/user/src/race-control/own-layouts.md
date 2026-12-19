# Own race views

Besides the designs that come with SlotPilot ([Race views and presets](race-views.md)), a club can put together race views of its own: **layouts**. A layout places blocks, small views such as the race clock, the standings or the lane cards, on a grid, with a variant for wide screens and, if you like, for tall screens and phones. A layout is an extension package; its format is described in [Layout format](../reference/layout-format.md).

> **Note:** This version shows a layout that is switched on as a race view: in the view chooser under **Own layouts**, its tile a sketch of where its blocks lie, and in the menu after the designs that come with SlotPilot. Administrators list, preview, make, edit, copy, switch on and off, export and delete layouts on the **Layouts** tab of the extensions page ([Layouts](../operations/themes-and-extensions.md#layouts)), the editor with the real race view as its preview; other programs can change them over the [API](../reference/api.md).

## The blocks

Each block fills the rectangle of cells the layout gives it and sizes its content to it. The blocks that show lanes show those the display shows. A block's settings are written in the layout's `settings`: most of them `true` or `false`, some a text, a number or one of a few words, as the tables say; one that is left out, or has a value the block cannot use, has the default given here.

### Blocks of the race

| Block | What it shows | Settings |
|---|---|---|
| `clock` | The race clock: the time left when the run has a time limit, otherwise the time driven so far, with what it counts above it and a bar of the time done below it. | `caption` (what it counts, on), `progress` (the bar, on) |
| `laps` | The lap counter: the leader's laps, in a race over laps with the laps to drive, e.g. `12 / 40`. | `caption` (on), `to_go` (the laps still to go in a race over laps, off) |
| `standings` | The standings as a list, leader first: place, the lane's colour, the driver, then laps, last lap, best lap and, in a race, the gap. Best laps are coloured as on the lane cards; a driver who has finished, or a knock-out race's mark, shows in the place of the gap. | `laps`, `last`, `best`, `gap` (each column, all on) |
| `lane-cards` | The cards of the TV big screen, one per lane. | `pictures` (photo of the driver and image of the car), `tiles` (best lap and gap, with penalties and pit stops), `gauges` (tank and tires), all on |
| `start-lights` | The start lights of the start mode, as large as the block, and below them the start marks of the lanes: false start, the countdown to a lane's own green in a pursuit race, the reaction time. | `dark` (show the lights while nothing is lit, on), `marks` (the lanes' start marks, on) |
| `status` | The race's state as on the TV big screen: ready, running, paused, a chaos switch on, the finish once the first driver has it, over. | none |
| `header` | The head of the TV big screen: the logos, the session, the weather, the state and the race clock. | `logos` (the display's and the track's logos), `session`, `weather`, `state`, `clock`, all on |
| `footer` | The foot of the TV big screen: the fastest lap, the newest race event for ten seconds and the track's name. | `fastest`, `event`, `track`, all on |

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
| `logo` | The logo of the display's theme, and the track's logo beside it. With an image of the layout's own (`"image": "images/club.svg"`), the block shows that image in place of the theme's logo. | `display` (the theme's logo or the layout's image, on), `track` (the track's logo, on) |
| `text` | A title or a few lines of your own, in the middle of the block's height. Several lines are kept as written. For displays in another language you can give the text once more in that language; a display shows the text of its language, else `text`. | `text` (the words, at most 500 characters), `text_de` and `text_en` (the words for displays in German or English, empty), `size` (`small`, `text`, `title` or `large`; `title`), `align` (`left`, `center` or `right`; `left`), `box` (on a background like the foot of the TV big screen, off) |
| `image` | An image of the layout's own, such as a sponsor's logo (`"image": "images/sponsor.png"`), as large as the block. In a row that takes its content's height (`fit_rows`) the image takes the height the other blocks give it. | `fit` (`contain`: the whole image; `cover`: it fills the block and is cut at the edges; `contain`) |
| `time-of-day` | The time on the display's clock, as large as the block, written as the display's language writes it. | `seconds` (off), `date` (the date above the time, off) |
| `signup-qr` | The QR codes of the [guests' sign-up](guest-sign-up.md) as the slide show shows them: the Wi-Fi's code first if a Wi-Fi is set, then the code of the sign-up page. | `wifi` (the Wi-Fi's code too, on) |
| `ticker` | A band of the newest race events, newest first, as the log of the race views says them. When they do not fit, they run across the band from right to left (not on devices set to reduce motion). | `count` (how many race events, 1 to 12; 5), `move` (run across when too wide, on) |

The QR codes of the block `signup-qr` show only while the sign-up is open and the slide **QR codes of the sign-up** of the [slide show](slide-show.md) is switched on: race control decides there whether displays show the codes. While the sign-up is closed, the block stays empty.

The start lights over the whole screen show on every display while they count down, but not over a layout that has the block `start-lights` in each of its variants: there they show in the block. If only some variants have it, the start lights over the whole screen show on all of them; switch **Start lights on the display** off when setting up the display to show them only in the block.

### Blocks of commands

| Block | What it shows | Settings |
|---|---|---|
| `chaos-button` | The [chaos button](race-views.md#the-chaos-button) as a block: the race's state above one large button that calls chaos while something runs. Anyone may press it, also without a login. | none |
| `race-control` | Race control's buttons, as over the race views: start, pause, resume, end, with the reason when a start is held back. | none |
| `phone` | The [phone view](race-views.md#the-phone-view) as a block: a card per lane, with chaos for everyone and pause and resume for race control. | none |

These blocks give only what the login of the browser allows, whatever the layout says: race control's buttons and the phone's pause and resume appear and work only when race control or an administrator is logged in on that display; without a login the block `race-control` stays empty. Chaos, as on the chaos button, anyone may call.

Where race control's buttons show depends on the blocks every variant of the layout has:

- With `race-control` in every variant, the buttons are in that block, also during a run, and never over the layout. Race control's keys (Enter, space, Escape) work as on the other race views.
- With the phone in every variant, the layout acts as the phone view: race control's buttons over it while the phone has no pause or resume of its own, the lanes chosen on the display, and a warning tone when the connection is lost during a run.
- With the chaos button in every variant, the layout acts as the chaos button: for race control its buttons take the chaos button's place while nothing runs, there are no keys, and a lost connection always sounds a warning.
- Otherwise race control's buttons lie over the layout while the race does not run, as over the TV big screen; a block `race-control` in only some variants then stays empty.
