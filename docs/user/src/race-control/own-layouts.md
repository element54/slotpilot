# Own race views

This page shows how to make a layout, change it, use it on the displays and share it. The blocks you can use, and what each one can do, are listed at the end ([The blocks](#the-blocks)).

In short: open **Admin** → **Appearance & output** → **Extensions**, the **Layouts** tab, and click **New layout**. In the editor, drag blocks such as the race clock or the standings onto the preview, place them, and click **Save**. The layout is then a race view like the others: choose it under **Own layouts** when you set up a display.

## What a layout is

A layout is a race view of your own. It is made of blocks: small parts such as the race clock, the standings, the lane cards, a text or your club's logo. The blocks lie on a grid, 12 columns by 12 rows unless you choose others; each block covers a rectangle of cells.

A layout can have up to three variants, each with a grid and blocks of its own:

- **Across** for screens wider than high, such as a TV or a projector. Every layout has it.
- **Upright** for screens higher than wide, such as a monitor turned on its side.
- **Phone** for phones held upright.

A display shows the variant that fits its screen. Without an upright or phone variant, it shows the next one there is: upright, else across.

<div class="gallery pairs">
<figure><div class="pair"><a href="../images/race-control/own-layout-light.png"><img src="../images/race-control/own-layout-light.png" alt="A layout of a club's own, light colour scheme: the club's logo, the title Club Night Cup and the time of day on top; the standings of four lanes with the race clock and the lap counter beside them; the lap chart and the best laps; the race events and a sponsor's logo at the bottom." width="160"></a><a href="../images/race-control/own-layout-dark.png"><img src="../images/race-control/own-layout-dark.png" alt="The same layout in the dark colour scheme: the club's logo, the title and the time of day on top, the standings, the race clock, the lap counter, the lap chart, the best laps, the race events and a sponsor's logo." width="160"></a></div><figcaption><strong>A club's own layout</strong>: the club's logo, a title and the time on top, the standings, the race clock, the laps, the lap chart and the best laps, the race events and a sponsor at the bottom.</figcaption></figure>
</div>

A layout follows the display's settings like the designs that come with SlotPilot: its lanes, colour scheme, theme, language and sound. Its size follows the screen: a layout looks the same on a small and a large screen of the same shape.

## Making a layout

Only administrators make and change layouts, on a screen at least 900 pixels wide (on a phone you can only look at them, see [On a phone](#on-a-phone)).

1. Open **Admin** → **Appearance & output** → **Extensions** and the **Layouts** tab.
2. Click **New layout** and choose the package it goes into: a new one, or one made here (see [Packages made here](../operations/themes-and-extensions.md#packages-made-here)). SlotPilot makes a layout named "New layout" with all three variants, each with the race clock, the lane cards and the standings, and across and upright the logo too, and opens the editor on it.
3. Give it a **Name**, such as "Club night".
4. Change, add and remove blocks as below.
5. Click **Save**.

The new layout is switched on at once: displays can show it as soon as it is made.

Instead of starting anew you can copy a layout: **Copy** in a layout's row on the **Layouts** tab, or a race view that comes with SlotPilot (see [Copying a race view of SlotPilot](#copying-a-race-view-of-slotpilot)). A copy asks for its package too.

## The editor

![The layout editor: on the left the preview of the layout Club night across, at the scene Racing, with a dashed outline around each block and the title selected with its handles; on the right the name, the tabs Blocks and Grid, the palette of blocks in groups and the list of the layout's blocks, the text selected.](../images/operations/layout-editor.png)

On the left is the preview: the real race view with your layout, at a scene of the sample race (**Start lights**, **Racing**, **Paused**, **Finish**) or **Live**. Above it you choose the variant you work on. On the right are the layout's **Name** and two tabs, **Blocks** and **Grid**.

Nothing is kept until you click **Save**. **Back to the list** and **Cancel** ask first if you have changed something, and so does leaving the page.

### Adding blocks

The **Blocks** tab starts with the palette, **Add a block**, in groups: **Race**, **Times**, **Extras**, **Design** and **Commands**.

- Drag a block onto the preview: it lands on the cell under the pointer.
- Or click it: it goes onto the first free cells.

A variant has at most 40 blocks.

### Moving blocks and changing their size

Click a block on the preview, or in the list **Blocks of the variant …**, to select it. A frame with handles shows around it.

- Drag the block to move it, or a handle to make it larger or smaller. It snaps to the cells of the grid.
- With the keyboard, **Tab** goes from block to block, the arrow keys move the selected block by a cell, **Shift** with an arrow key makes it wider or higher, **Delete** removes it and **Esc** ends a drag and puts it back.
- Or type its **Column**, **Row**, **Width in columns** and **Height in rows** in the form below the list (counted from 1).

Blocks may overlap. The list shows them in the order they are drawn: a block further down lies on top. Move a block up or down there with the arrows, or remove it.

### A block's settings and images

The form below the list shows the selected block: its place, and its **Settings**, such as which columns the standings show or the words of a text. Most settings are switches; what each block has is listed in [The blocks](#the-blocks).

The texts of a **Text** block may show values of the race, such as the lap or the time of day: below each text, **Insert placeholder** lists them and puts the one you pick where the cursor was in the text, in place of any text you had selected, then puts the cursor back after it (into a text you have not clicked yet, at its end). If a text has a placeholder that does not exist, or a brace without its partner, the editor says so below the field; you can still save, and displays then show the text exactly as written. See [Placeholders in a text](#placeholders-in-a-text).

The blocks **Logo** and **Image** can have an **Image** of the layout's own: click **Choose image** and pick a PNG, JPEG, WebP or SVG file of at most 10 MiB, such as the club's logo or a sponsor's. The image is saved in the layout and travels with it.

### The grid

The **Grid** tab sets the grid of the variant you work on:

- **Columns** and **Rows**, 1 to 24 each. Fewer columns or rows keep the blocks on the grid.
- **Space at the top and bottom**, **Space at the left and right** and **Space between cells**. They are in pixels of the size the variant is made for (across 1600 × 900, upright 900 × 1600, phone 390 × 844) and grow and shrink with the screen.
- **Rows that fit their content** and **Columns that fit their content**: such a row is as high as its blocks need, and the other rows share the room left. This suits a row with a text. Most blocks have no size of their own, so a row that has only such blocks would have no height; the editor warns about it.

### Variants

Above the preview, **Across**, **Upright** and **Phone** switch between the variants. **Add …** adds a missing one as a copy of the one shown. The delete button beside them removes the variant shown, upright or phone; across always stays. The preview has the shape of the variant, so you see it as a screen of that shape shows it.

### Saving

**Save** checks the layout first. A value that breaks a rule, such as a block that reaches past the edge of the grid, is marked at its field, and the layout is not saved until you fix it. While the layout breaks a rule, the preview shows it as it was before.

After saving, every display that shows the layout takes the change at once.

## Copying a race view of SlotPilot

Under **Views to copy**, the **Layouts** tab lists the race views that come with SlotPilot and are made of blocks: **TV big screen**, **Timing tower**, **Driver cockpit**, **Driver cockpit: columns**, **Analog: sports gauges**, **Analog: chronograph**, **Analog: vintage board** and **Lane boards**. **Copy as own layout** makes a layout from one and opens the editor: a good start if you only want to add a logo or a sponsor, or leave something out.

**Phone**, **Chaos button** and **Tournament bracket** are not made of blocks and cannot be copied; place them in a layout as the blocks `phone`, `chaos-button` and `bracket`.

The copy is drawn on its grid, like any layout. It looks like the race view it was copied from, though not to the pixel: a copy of the timing tower is a little smaller than the tower and may leave out the interval column sooner, the margin of a copy of either driver cockpit differs a little on screens of another shape than 16:9, and a copy of the vintage board or of the lane boards lies on the background of the theme rather than on the board's paper or the chequered flag.

## Showing a layout on a display

A layout that is on is a race view like the others:

- On **Public** → **Set up a display**, its tile is in the group **Own layouts**, with a sketch of where its blocks lie. Choose its lanes and settings, then open it, copy its link or show its QR code (see [Setting up a display](race-views.md#setting-up-a-display)).
- The menu's **Displays** section lists it once it is saved as a preset with **Show in menu** ticked.
- Its link names its id, `<package>/<layout>`, such as `/view/club-night/club-night` for a layout "Club night" made here in a new package.
- Save it as a preset, like any setup of a display (see [Presets](race-views.md#presets)).
- The slide show shows between races over a layout too, if the display has **Slide show while idle** on (see [Slide show](slide-show.md)).
- The arrow keys and swipes step through it as through the other designs.

A layout with the block `ghost`, `cockpit-cards`, `cockpit-columns`, `lane-boards` or `phone` offers **Ghost lap** when you set up the display. A layout with blocks of commands may change where race control's buttons show (see [Blocks of commands](#blocks-of-commands)).

To take a layout off the displays without deleting it, switch **On** off in its row on the **Layouts** tab. A display that shows it then shows **Set up a display**, and a preset its first view. Switch it on again and the links and presets work as before.

Deleting a layout's package on the **Installed** tab, or removing the layout from a package made here (**Remove** in the package's details), asks first and names the presets that show it; links and presets that name it act the same way afterwards.

## When a block is missing

A layout may name a block this SlotPilot does not have, for example a block of a plugin that is not installed, switched off or too old. The layout still works:

- On the displays, the block's field stays empty. Only an administrator logged in on the display sees a small puzzle mark there, "Block missing: …", with the block's type.
- A block of a plugin whose code fails leaves its field empty as well; an administrator logged in sees "Block failed: …" there, and the error is in the plugin's log (see [Plugin format](../reference/plugin-format.md#in-the-browser)).
- On the **Layouts** tab, the sketch shows the block as a dashed outline.
- In the editor, the block is marked in the list, and its form says that displays leave its field empty. You can keep it, for when the plugin comes back, or remove it.

## On a phone

On a screen narrower than 900 pixels, the **Layouts** tab only lets you look: you can preview layouts and switch them on and off. Making, copying and editing need a wider screen; the tab says so.

## Sharing a layout

**Export** in the row of the layout's package on the **Installed** tab of the **Extensions** page gives a ZIP file with the layout and its images. **Upload package …** on the same tab adds such a file on another SlotPilot (see [Importing and exporting](../operations/themes-and-extensions.md#importing-and-exporting)). Before you share a layout, make sure you may pass on its images.

A layout can also be written by hand: its format is described in [Layout format](../reference/layout-format.md). Your layouts are part of every [backup](../operations/backup-and-restore.md), with whether each is on.

## The blocks

Each block fills the rectangle of cells the layout gives it and sizes its content to it. The blocks that show lanes show those the display shows. A block's settings are written in the layout's `settings`: most of them `true` or `false`, some a text, a number or one of a few words, as the tables say; one that is left out, or has a value the block cannot use, has the default given here.

### Blocks of the race

| Block | What it shows | Settings |
|---|---|---|
| `clock` | The race clock: the time left when the run has a time limit, otherwise the time driven so far, with what it counts above it, a bar of the time done below it and, beside it, the rain or a change of weather coming, as the head of the TV big screen shows it. | `caption` (what it counts, on), `progress` (the bar, on), `weather` (on) |
| `laps` | The lap counter: the leader's laps, in a race over laps with the laps to drive, e.g. `12 / 40`. | `caption` (on), `to_go` (the laps still to go in a race over laps, off) |
| `standings` | The standings as a list, leader first: place, the lane's colour, the driver, then laps, last lap, best lap and, in a race, the gap. Best laps are coloured as on the lane cards; a driver who has finished, or a knock-out race's mark, shows in the place of the gap. The list grows with its field: with few drivers its text is larger and its lines higher. In a narrow field it leaves out the last lap and then, in a race, the best lap (otherwise the laps), so that the text can be larger; in a tall, narrow field each driver gets two lines (see below the table). | `laps`, `last`, `best`, `gap` (each column, all on) |
| `lane-cards` | The cards of the TV big screen, one per lane. | `pictures` (photo of the driver and image of the car), `tiles` (best lap and gap, with penalties and pit stops), `gauges` (tank and tires), all on |
| `start-lights` | The start lights of the start mode, as large as the block, and below them the start marks of the lanes: false start, the countdown to a lane's own green in a pursuit race, the reaction time, and before a race who is ready. | `dark` (show the lights while nothing is lit, on), `marks` (the lanes' start marks, on) |
| `status` | The race's state as on the TV big screen: ready, running, paused, a chaos switch on, the finish once the first driver has it, over. | none |
| `header` | The head of the TV big screen: the logo, the session, the weather, the state and the race clock. | `logos` (the logo), `session`, `weather`, `state`, `clock`, all on |
| `footer` | The foot of the TV big screen: the fastest lap, the newest race event for 10 s and the track's name. | `fastest`, `event`, `track`, all on |
| `tower-list` | The board of the timing tower: the session, the track, the weather and the state above the standings as a table, leader first, with laps, last and best lap, speed, gap, interval and tank as there is room and as the race has them, and the legend of the lap colours. | none |
| `tower-side` | The column beside the timing tower's board: the race clock, the fastest lap and the race events, newest first. | none |
| `cockpit-cards` | The cards of the driver cockpit, one per lane the display shows, side by side and in rows as they come out largest (a card is upright, the values below the last lap, when that makes it larger): the lane, the driver, the lap and the place on top, the last lap in large digits with the difference to the driver's own best, the latest laps, the tank, the gap to the car ahead and the track power; above the cards, while it rains or a change comes, the weather once for all lanes. With **Ghost lap** on, the ghost bar under the last lap. | none |
| `cockpit-columns` | The columns of **Driver cockpit: columns**, one per lane the display shows, side by side (in two rows from nine lanes): the lane, the place, the driver and the lap on top, the last lap with the difference to the driver's own best, the latest laps newest first, the tank and the gap to the car ahead. With **Ghost lap** on, the ghost bar under the last lap. | none |
| `track-power` | The bar below the columns of **Driver cockpit: columns**: whether the track has power, the state of the run and, while it rains or a change comes, the weather. | none |
| `sport-header` | The head of **Analog: sports gauges**: as the head of the TV big screen, a little smaller, the state only while the race is not running. | none |
| `sport-dials` | The cards of **Analog: sports gauges**, one per lane the display shows, side by side and in rows as they fit: a large dial of the last lap time with the best lap marked, all dials on one scale, the fuel gauge and the lap count on flip digits, with the best lap and the gap below. | none |
| `chrono-header` | The head of **Analog: chronograph**: the logo, the session, the state (only while the race is not running) and the weather, smaller than the head of the TV big screen, with the legend of the marks on the watches on the right instead of the race clock. | none |
| `chrono-watches` | The stopwatches of **Analog: chronograph**, one per lane the display shows, side by side and in rows as they fit: the hand in the lane's colour runs with the lap under way, a grey hand stands at the last lap and the best lap is marked on the rim; small dials count the laps and show the tank. All watches turn at the same pace. A watch much higher than wide shows the driver larger above it and the last lap, best lap and speed in large figures below it. | none |
| `vintage-board` | The board of **Analog: vintage board**: on top a badge with the session and the state (only while the race is not running), the weather and the logo; below, a brass panel per lane the display shows, side by side and in rows as they fit, with the driver, the place and the gap, a dial of the last lap against the driver's own average, the fuel gauge and the lap count on flip digits; a panel much wider than high gets larger flip digits with the best lap and speed beside them. | none |
| `vintage-clock` | The race clock beside the panels of **Analog: vintage board**: a dial of the time or laps done, below it the time or laps as a number and the fastest lap. | none |
| `boards-header` | The head of **Lane boards**: the track's name, the weather while the race has rain (also that it is dry), the track record and the logo. | none |
| `lane-boards` | The boards of **Lane boards**, one per lane the display shows, side by side and in rows as they come out largest, with a field per value the race uses; from six lanes on without the car's image and the speed of the best lap. With **Ghost lap** on, a row with the ghost bar. | none |
| `boards-footer` | The foot of **Lane boards**: a line of the progress, the track power, the fastest lap, the newest race event, the kind and state of the race and the race clock. | none |

### Blocks of times and analysis

| Block | What it shows | Settings |
|---|---|---|
| `last-laps` | The latest laps of each lane, newest first, the newest bold, marked as in the driver cockpit: the fastest lap of all lanes, the driver's own best, a lap far slower than it. A narrow block shows fewer laps rather than tiny ones; at most six. | `marks` (the marks, on) |
| `best-laps` | The best lap of each lane, fastest first, with its place among all lanes and the gap to the fastest lap. A narrow block leaves out the gap rather than show tiny text. | `gap` (on) |
| `lap-chart` | The lap times of each lane over the laps, a line per lane in its colour, as on the analysis page. It shows the laps since the display shows it, at most the latest 50, and starts again with a new run. | `axes` (the times and laps at the edges, on) |
| `sectors` | In practice and qualifying, on a track with timing points: the sector times of each lane's lap under way, those not yet driven of the lap before faded, and below them those of the driver's best lap. A sector as fast as the best of all best laps shows in the fastest lap's colour, one as fast as the driver's own best lap in the personal best's. | `best` (the best lap's sectors, on) |
| `ghost` | The ghost bar of each lane, as in the driver cockpit: the reference lap against the lap under way, in practice and qualifying. A layout with this block offers **Ghost lap** on **Set up a display**; switch it on there. | none |
| `best-notice` | A new track record or fastest lap, large, for 10 s; in between the fastest lap of the run. | `personal` (personal bests too, off), `fastest` (the fastest lap in between, on) |

### Blocks of the kinds of race

| Block | What it shows | Settings |
|---|---|---|
| `fuel` | The tank of each lane, the pit stops and, below, how many laps it lasts and where to refuel, as the driver cockpit says it. A narrow block leaves out the pit stops rather than show a tiny tank. | `hint` (laps left and where to refuel, on), `pits` (on) |
| `tires` | The tires of each lane, and above them the rain or a change of weather coming. | `weather` (on) |
| `heat-plan` | The heats of a race in heats, or the groups of a [qualifying in groups](practice-qualifying-race.md#the-groups), with their drivers on their lanes and where each stands; the heat under way or next stands out. | `driven` (the heats driven, on) |
| `bracket` | The tournament bracket, as on the display **Tournament bracket**. It needs a large block to be read. | none |
| `evening` | Where the race day stands: what comes next, then every section and whether it is driven. | `next` (what comes next, on), `done` (the sections driven, on) |
| `series` | The table of the race series the race day belongs to: place, driver or team, points, at most ten lines; on a display of only some lanes, their drivers stand out and keep their line. | `title` (the series' name and race day above the table, on) |

Blocks that have nothing to show now, such as the tank in a race without fuel or the series when the race counts for none, say so in their field.

The lists (standings, last and best laps, sector times, tank, tires, heat plan, race day and series) grow with their block: where a block is higher than the list needs, the text gets larger and the lines higher, so that the list fills the block rather than leave it empty below. In a tall, narrow block, where one line each would leave the text small, the standings, the last and best laps, the tank and the tires give each driver two lines, the name above the numbers or the bar, so that the text can be larger.

### Blocks of design

| Block | What it shows | Settings |
|---|---|---|
| `logo` | One logo, as large as the block: an image of the layout's own (`"image": "images/club.svg"`) if it has one, else the track profile's logo, else the theme's, else the SlotPilot logo (see [The designs](race-views.md#the-designs)). **Show logo** of the display hides the track's, the theme's and the SlotPilot logo, not the layout's image. | `display` (the theme's or the SlotPilot logo, and the layout's image, on), `track` (the track's logo, on); a layout saved when the block showed two logos side by side keeps its settings and shows the first logo they allow |
| `text` | A title or a few lines of your own, in the middle of the block's height. Several lines are kept as written. For displays in another language you can give the text once more in that language; a display shows the text of its language, else `text`. The text may show values of the race in braces, such as `{session}` or `{t:lap} {lap}` ([below](#placeholders-in-a-text)). | `text` (the words, at most 500 characters), `text_de` and `text_en` (the words for displays in German or English, empty), `size` (`small`, `text`, `title` or `large`; `title`), `align` (`left`, `center` or `right`; `left`), `box` (on a background like the foot of the TV big screen, off) |
| `image` | An image of the layout's own, such as a sponsor's logo (`"image": "images/sponsor.png"`), as large as the block. In a row that takes its content's height (`fit_rows`) the image takes the height the other blocks give it. | `fit` (`contain`: the whole image; `cover`: it fills the block and is cut at the edges; `contain`) |
| `time-of-day` | The time on the display's clock, as large as the block, written as the display's language writes it. | `seconds` (off), `date` (the date above the time, off) |
| `signup-qr` | The QR codes of the [guests' sign-up](guest-sign-up.md) as the slide show shows them: the Wi-Fi's code first if a Wi-Fi is set, then the code of the sign-up page. | `wifi` (the Wi-Fi's code too, on) |
| `ticker` | A band of the newest race events, newest first, as the log of the race views says them. When they do not fit, they run across the band from right to left (not on devices set to reduce motion). | `count` (how many race events, 1 to 12; 5), `move` (run across when too wide, on) |

The QR codes of the block `signup-qr` show whenever the sign-up is open, whether or not the slide **QR codes of the sign-up** of the [slide show](slide-show.md) is switched on. When the sign-up is opened again with a new key, or the Wi-Fi changes, the block shows the new codes by itself. While the sign-up is closed, the block stays empty; to stop showing the codes, close the sign-up or take the block out of the layout.

The start lights over the whole screen show on every display while they count down, but not over a layout that has the block `start-lights` in each of its variants: there they show in the block. If only some variants have it, the start lights over the whole screen show on all of them; switch **Start lights on the display** off when setting up the display to show them only in the block.

#### Placeholders in a text

A `text` block can show values of the race that change as it runs, written in braces as on certificates: `{session}` for what runs, `{lap}` and `{laps}` for the leader's lap and the laps to drive, `{time_left}`, `{time_of_day}`, `{leader}`, `{fastest_lap}`, `{weather}` and more, and words in the language of the display such as `{t:lap}` ("Lap" or "Runde"). A line whose placeholders are all empty is left out: `{t:weather}: {weather}` shows only while it rains or the weather changes. The full list, and how to write a brace itself, is in [Placeholders](../reference/placeholders.md#in-race-views).

A text with a placeholder that does not exist, or a brace without its partner, shows exactly as written, braces and all; the layout editor points out what to fix.

### Blocks of commands

| Block | What it shows | Settings |
|---|---|---|
| `chaos-button` | The [chaos button](race-views.md#the-chaos-button) as a block: the race's state above one large button that calls chaos while something runs. Anyone may press it, also without a login. | none |
| `race-control` | Race control's buttons, as over the race views: start, pause, resume, end, with the reason when a start is held back. | none |
| `phone` | The [phone view](race-views.md#the-phone-view) as a block: a card per lane, with chaos for everyone and pause and resume for race control. | none |

These blocks give only what the login of the browser allows, whatever the layout says: race control's buttons and the phone's pause and resume appear and work only when race control or an administrator is logged in on that display; without a login the block `race-control` stays empty. Chaos, as on the chaos button, anyone may call.

Where race control's buttons show depends on the blocks every variant of the layout has:

- With `race-control` in every variant, the buttons are in that block, also during a run, and never over the layout. Race control's keys (**Enter**, **Space**, **Esc**) work as on the other race views.
- With the phone in every variant, the layout acts as the phone view: race control's buttons over it, beside the phone's own pause and resume only **Controls** with the others, the lanes chosen on the display, and a warning tone when the connection is lost during a run.
- With the chaos button in every variant, the layout acts as the chaos button: for race control its buttons take the chaos button's place while nothing runs, there are no keys, and a lost connection always sounds a warning.
- Otherwise race control's buttons lie over the layout, which makes room for them, folded during a run as over the TV big screen (see [During a run](race-views.md#during-a-run)); a block `race-control` in only some variants then stays empty.

A layout with the chaos button in any of its variants is, like the chaos button, never covered: no winner screen, finish screen of a heat or slide show lies over it, so the button can always be pressed.

Where the buttons lie over the layout or below the phone's own, **Show race control's buttons** in the [display settings](race-views.md#a-display-that-only-shows) switches them off for a display.
