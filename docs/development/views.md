# Race views

This page describes how the UI knows, mounts and draws its race views. It covers:

- the directory of the views and their ids: the views built in, the layouts of packages and the views of plugins;
- the frame around a view and the interface a view is given;
- blocks, the small views of a layout, and the layout format in the UI;
- drawing a layout, the blocks built in and the views built in that are made of blocks;
- the views and blocks of plugins, the version of the interface, and why nothing isolates them in the page.

## Overview

A race view is a page a display shows, `/view/<id>?…` ([ui.md](ui.md#race-views) describes the views, their links and presets). The frame around a view, `ui/src/views/ViewPage.svelte`, keeps what every view shares ([What the frame keeps](#what-the-frame-keeps)). What differs from view to view is not asked by a view's name but read from its entry in the directory:

- `ui/src/lib/views/viewIds.ts`: the names of the views built in and their order, and their ids; no imports, so that the scripts under `ui/scripts/` read it too.
- `ui/src/lib/views/directory.ts`: the entries and the lookups, plain TypeScript (Lucide icons, `viewIds.ts`, what a layout can do from `lib/blockLayouts/`, and the revision of the entries as state), tested in `directory.test.ts`.
- `ui/src/lib/views/packages.svelte.ts`: the views of packages a page knows, loaded from the service and put into the directory ([Entries of packages](#entries-of-packages)).
- `ui/src/lib/views/pluginModules.ts`: the modules of the views and blocks of plugins, loaded from the service when first shown ([Views and blocks of plugins](#views-and-blocks-of-plugins)).

The views built in come first; the layouts of packages and the views of plugins that are on follow them once the page has loaded them.

## The directory

### The names and the ids

`viewIds.ts` holds:

- `builtinViewNames`: the short names of the eleven views built in (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `boards`, `bracket`, `chaos`) in the order of the arrow keys;
- `aliasedViewNames`: the first ten of them, whose short name was their id before the prefix;
- `builtinViewId(name)`: the id of each, `slotpilot-<name>` (`slotpilot-tv`). For the first ten the short name is the view's alias, its id before ([Ids and aliases](#ids-and-aliases));
- `shortName(id)`: the short name back (an id without `slotpilot-`), as i18n keys (`view.design.<name>`) and picture files (`design-<name>-<mode>.png`) use it; they keep the short names, as they are no ids;
- `LAYOUT_DRAFT_VIEW` (`slotpilot-layout-draft`): the view the layout editor's preview opens, which only a preview may open ([extensions.md](extensions.md#previews-of-other-extensions)).

The module has no imports and only TypeScript that can be stripped (`erasableSyntaxOnly`): the screenshot scripts run under plain Node and import it as `../src/lib/views/viewIds.ts`. They read only this module, never `directory.ts`, which needs Svelte components for its icons. `pnpm check` (`tsc -p tsconfig.node.json`) checks it as the scripts load it.

### An entry

`ViewEntry` in `directory.ts`:

| Field | Meaning |
|---|---|
| `id` | the id links and presets use (`ViewId`) |
| `aliases` | older names still understood in links and presets, never written and never to be dropped (each of the first ten views built in has its short name) |
| `kind` | `builtin`, `layout` for the layout of a package, or `plugin` for a view of a plugin |
| `names` | its name (`title`: the page's title and the name above the chooser's actions), its tile in the chooser (`tile`) and the tile's note (`note`), each a `Label`: an i18n key (`{key}`) for those built in, its own text (`{text}`) for a layout's name and a plugin's title and note; `labelText(label, t, language)` in `lib/i18n.ts` gives the text |
| `group` | its group in the chooser: `big`, `driver`, `analog` or `other`; `own` for the layouts of packages, `plugin` for the views of plugins (`viewGroups()` has each of these two only while there are any) |
| `icon` | its Lucide icon, which the side menu shows beside each preset of this view |
| `shape` | the screen it is made for: `wide`, `tall` (the timing tower) or `phone`; previews take their size from it |
| `lanes` | it shows lanes, and so has lanes, speeds, sound, the start lights and the winner screen to choose |
| `rotation` | the arrow keys and swipes step to it and from it |
| `ghost`, `rain`, `slideshow` | it may show the ghost, the rain falls over it, the slide show covers it while nothing is under way |
| `logo` | it shows the one logo of a race view, which the display may hide ([The logo](#the-logo)) |
| `resultLook` | how the frame's result screens look over it: `standard` or `vintage` |
| `covered` | the frame's screens (bracket and evening results, slide show, no lanes, winner and heat) cover it; if not, it comes before them |
| `lostConnection` | when it sounds the warning of a lost connection: `none`, `always` (a device of its own) or `during_run` |
| `laneChoice` | its lanes come from the link (`link`) or are picked on the display (`pick`) |
| `controls` | where race control's commands show: the frame's `overlay`, beside the `phone`'s own buttons, in the bracket's `footer`, in place of the `chaos` button (without keys), or in a `block` of a layout that has the block `race-control` in every variant (no overlay, at any time); a layout with the phone or the chaos button in every variant is `phone` or `chaos` as those views are. A display can do without them (`controls=off`, preset field `controls`, missing means on; a checkbox on **Set up a display**) where they are `overlay`, `phone` or `footer` (`controlsHideable`): `controlRole` in `preview.ts` then takes the login from the buttons, dialogs and keys of race control, the pause too, but not from the side menu and the phone's own buttons |
| `arming` | the display is armed first, before it acts on a press |
| `startLights` | where the start lights show while they count down: the frame's over the view (`frame`, every view built in), or a block of a layout that has the block `start-lights` in every variant (`block`), so the frame's stay away |
| `hint` | a line the chooser shows under the tiles while it is chosen, or `null` |
| `settings` | its own settings as a form description ([ui.md](ui.md#forms-from-a-description)); empty for those built in |
| `layout` | for a view built in that is made of blocks, its layout (`BuiltinLayout`, `builtinLayout(name)` in `ui/src/lib/blockLayouts/builtin.ts`): what the view is drawn as, and what a copy as a layout of one's own starts with; `null` for the others and for layouts of packages. The eight views of a grid have one ([Views built in made of blocks](#views-built-in-made-of-blocks)); the phone, the chaos button and the bracket are components of their own and have none |
| `layoutPackage` | for a layout of a package, the layout as `GET /api/views` gives it (`PackageLayout`: its id, name, version, the layout as this UI read it, the addresses of its images), which the view is drawn from; `null` for the others |
| `pluginView` | for a view of a plugin, where its module is served and its plugin (`PluginModuleSource`: `plugin` `{id, version, settings}`, `base`, `module`); `null` for the others |

The views built in, by their short names (their ids are `slotpilot-<name>`):

| View | Group | Shape | Lanes, rotation | Ghost | Rain | Slide show | Logo | Result look | Covered | Lost connection | Lane choice | Controls |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| tv | big | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| tower | big | tall | yes | – | – | yes | yes | standard | yes | none | link | overlay |
| cockpit | driver | wide | yes | yes | yes | yes | – | standard | yes | none | link | overlay |
| columns | driver | wide | yes | yes | yes | yes | – | standard | yes | none | link | overlay |
| phone | driver | phone | yes | yes | – | – | yes | standard | yes | during_run | pick | phone |
| sport | analog | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| chrono | analog | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| vintage | analog | wide | yes | – | yes | yes | yes | vintage | yes | none | link | overlay |
| boards | big | wide | yes | yes | yes | yes | yes | standard | yes | none | link | overlay |
| bracket | other | wide | – | – | – | – | yes | standard | – | none | link | footer |
| chaos | other | wide | – | – | – | – | – | standard | – | always | link | chaos, armed first |

`directory.test.ts` holds this table twice: against the entries, and against the functions that answer these questions, as they answered them before there was a directory.

Own settings may only have fields of the kinds `text`, `number`, `choice`, `color` and `switch` (`viewSettingKinds`), under keys of `a-z 0-9 _` starting with a letter, at most 32 characters, each once (`settingsFit`).

### The lookups

- `viewEntries()`: every entry, in the order of the arrow keys (views built in, then layouts, then plugins' views).
- `viewEntry(id)`: the entry of a canonical id, `null` for anything else, an alias too.
- `resolveViewId(idOrAlias)`: the canonical id a link or preset means, by its id or an alias; `null` if none.
- `isViewId(value)`: whether `value` is the id of an entry.
- `rotationOf()`: the ids the arrow keys and swipes step through, in a circle.
- `replayEntries()`: the entries a saved run can be replayed in on a display alone (those with lanes).
- `defaultView()`: the first entry, the TV big screen: what a preset without a known view shows.
- `viewGroups()`: the chooser's groups in its order, each with its entries in the order of their tiles (`chaos` before `bracket` among the others). Each view built in is in exactly one group, checked when compiled and by a test.

They are synchronous, and the lists are made only when the entries change, so they cost nothing on a display. Each reads the revision of the entries (`entriesRevision` in `entriesRevision.svelte.ts`) as Svelte state, so what a page derives from a lookup (the entry shown, `hasGhost`, the menu …) is derived again when the views of packages change.

A link with an id no view has opens the chooser, a preset with one shows the first entry; an id that may be a package's waits for the views of packages first ([Waiting for packages](#waiting-for-packages)).

The functions that asked by name before keep their names and read the directory: `showsLanes`, `showsLogo` (`route.ts`, which asked whether a display shows the track's logo before there was one logo), `hasGhost` (`ghost.ts`), `hasRainEffect` (`rain.ts`), `hasSlideshow` (`slideshow.ts`), `warnsOfLostConnection` and `alarmAudible` (`connectionAlarm.ts`), `showsRaceCommands` and `keyCommand` (`raceCommands.ts`), `stepDesign` (`switch.ts`) and `previewSize` (`lib/preview.ts`). Nothing else lists the views or has a type of the ids of those built in: a view is passed as a `ViewId`, a string, and the directory says whether it knows it.

### Who reads the directory

- **The chooser** (`ViewChooser.svelte`) reads:
  - its tiles: in the groups and order of `viewGroups()` (the views built in, then the groups `own` and `plugin` while there are any), named by the entry's `names.tile` and `names.note` (`DesignTiles.svelte`, through `labelText`), each with a sketch: a layout of a package by `LayoutSketch.svelte` (its wide variant, [ui.md](ui.md#view-chooser)), every other view by `DesignPreview.svelte` (prop `view`);
  - the view it starts with when its link names none: `defaultView()`;
  - the line under the tiles: `hint`;
  - its sections and switches: by `lanes`, `slideshow`, `rain` and `ghost`;
  - the name above the actions: `names.title`, and the summary beside it (`viewSummary` in `lib/views/chooser.ts`) by `lanes` and `ghost`.
- **The side menu** lists no views, only presets ([ui.md](ui.md#presets-in-the-menu)); `SideMenu.svelte` shows each with the `icon` of the view the preset names, the chooser's for one not known.
- **Replays and previews**: the results page offers a saved run's replay on one display in the views of `replayEntries()`, linked by `replayViewUrl(id, result)`; the themes tab and the theme editor preview the display in the same views. A preview's target names its view (`PreviewTarget` `{area: 'display', view, scene}`), which gives its address (`previewUrl`, from `viewPath`) and its size (`previewSize`, by `shape`).
- **Paths**: `viewPath(id)` is `/view/<id>`; `viewUrl`, `replayViewUrl` and `previewUrl` start with it, so no other place builds the path of a view.

### Ids and aliases

- **Ids.** A view built in has the id `slotpilot-<name>`; one built in later gets the same prefix and no alias. Links, presets, the chooser, its QR code, the replay links, the previews, the theme's display link, the guests' link to the phone view and the screenshot scripts write only the id.
- **Aliases.** Each view built in has one: its short name, which was its id before the ids had the prefix. Old links, printed QR codes, bookmarks and presets saved before name the views by it, so it is read wherever an id is:
  - `/view/<alias>` (also with a slash at the end) by `parseRoute`, a preset's `design` by `viewFromPreset`, both through `resolveViewId`.
  - An alias is never written, and **no alias may ever be dropped**: `directory.test.ts` holds each of the first ten views to its short name as its alias, and the later ones to none.
  - Reading is the migration: nothing on disk or in the database is rewritten, and a preset gets the id once it is saved again in the chooser.
  - Anything else unknown, a percent-encoded path too (`/view/%74v`), opens the chooser in a link and the first view in a preset, as before.
- **The address bar.** A view opened by an alias puts the address by its id into the address bar at once (`history.replaceState`), so bookmarks and copies of the address carry the id:
  - `canonicalViewAddress(pathname, search)` in `route.ts` gives `/view/<id>` (without a slash at the end) with the query as it is, letter by letter, unknown parameters and a replay's position included, and `null` for every other address.
  - `openedLink` in `lib/views/preview.ts` leaves a preview's address as it is, and a preset's address (`/preset/<slug>`) stays too.
  - There is no redirect in the service, which does not know the views' names. The view writes its address anew on every change anyway (`viewLink`).
- **The display's name.** A display names itself to the service by the id of its view and its lanes (`slotpilot-tv 1,3`, `displayName` in `lib/probe.ts`), in the service's log and the latency table of the track test page. The service keeps names up to 128 characters (`MAX_DISPLAY_NAME`); `probe.test.ts` checks that the longest name of a view built in, with 15 of 16 lanes, fits.
- **Older versions.** SlotPilot 0.1.0 knows no ids with the prefix: a new link opens its chooser, and a preset saved since opens there as the TV big screen, as its fallback for an unknown view.

### Ids and packages

Every id and every alias is reserved for packages: no package in the data folder may take one (`RESERVED_IDS` and `BUILTIN_PREFIX` in `crates/slotpilot-store/src/extensions/mod.rs`, mirrored in `ui/src/lib/appearance/validate.ts`). A view of a package has an id with a `/` (`<package>/<part>`, below), so it never meets an id or alias built in. The tests:

- The ids share their prefix with the themes built in (`builtin/extensions/slotpilot-*`); a test holds that no theme built in has the id of a view.
- The tests of the directory hold it to the mirror: each id starts with `BUILTIN_PREFIX` and passes `isValidId` and `isReservedId`; each alias is in `RESERVED_IDS`, none is an id, none comes twice.
- `validate.test.ts` holds the mirror to the service by reading `extensions/mod.rs` as text.

### Entries of packages

A layout of a package that is on is a race view like those built in: it has an entry in the directory, so links, presets, the slide show's covering, the arrow keys, replays and previews take it as they take a view built in.

- **Loading.** `ViewPackagesState` in `ui/src/lib/views/packages.svelte.ts` (one per page, `viewPackages`) loads `GET /api/views` (`api.viewPackages()`): the layouts that are on and usable, with the revision of the views. `loaded` says whether a load has come.
  - `main.ts` starts the load before any page mounts, beside the look, and waits for it at most `PACKAGES_DEADLINE_MS` (2 s); an answer after that is applied when it comes.
  - App.svelte and ViewPage.svelte pass each status's `views_revision` to `follow`, which loads again when it differs from the revision loaded, also when it is smaller (the service started again).
  - It loads once per revision while that load is on its way, and again after one that failed or gave another revision than the status: at once for the next status, else after `PACKAGES_RETRY_MS` (5 s), for the newest revision the status gave, until that is loaded. So a display whose link waits for a layout does not wait for a new status after a failed load. A load answered after a later one is dropped.
- **Registering.** `registerPackageEntries({layouts})` in `directory.ts` puts the layouts into the directory in place of those put there before, after the views built in, in the order given (the service sorts them by id), and counts up the revision of the entries. `defaultView()` stays the TV big screen.
  - A layout's entry: its id (no aliases), `kind: 'layout'`, its name as `{text}` for its title and tile, the note `view_packages.layout_note`, group `own`, the icon `layout-dashboard`, no own settings, `layout: null` and `layoutPackage`.
  - What its blocks let it do (`layoutCapabilities`): as the TV big screen, with race control's commands where its blocks of commands say, `ghost` for the ghost's block or the phone, `startLights: 'block'` for the block of the start lights in every variant, and `covered: false` without a slide show for the chaos button in any variant ([The blocks of commands](#the-blocks-of-commands)).
  - Left out: a layout with a reserved id, one whose id came before, and one this UI cannot read (`readLayout`).
- **Drawing.** `viewModule(entry)` in `ui/src/views/builtinViews.ts` gives the module of an entry: a view built in by its id, a layout drawn by `LayoutView` as a grid from `layoutPackage.layout`, with the addresses of its package's files (`layoutPackage.files`), where the blocks `image` and `logo` find the images the layout gives them.
  - The module is the same for the same entry, so the view stays mounted; a new revision gives new entries and so mounts a layout shown anew, with its change.
  - A layout switched off or deleted is no longer in the directory: a display showing it shows the TV big screen, its address keeping the id, and the layout again once it is back on. The frame takes the entry it shows from `shownEntry` (`host.ts`) and asks that entry's id (`shownDesign`), not the link's, what the view can do, so the fallback has the TV big screen's slide show, rain and keys, and the arrow keys and swipes step on from it. A view still pending ([Waiting for packages](#waiting-for-packages)) keeps the link's id: it waits, without a slide show or a step to another design.
- **Views of plugins.** `registerPackageEntries` also takes the plugins' views and blocks ([Views and blocks of plugins](#views-and-blocks-of-plugins)).
- **Chooser.** The chooser offers the layouts as tiles in the group `own` ([Who reads the directory](#who-reads-the-directory)). It follows a new revision: `viewGroups()` is part of the lists made anew with the entries.

### Waiting for packages

A link or preset may name a layout before the page has the views of packages. So that a display started before the service, or a slow answer, never loses it, `route.ts` keeps such a view pending instead of falling back at once:

- **Pending.** An id the directory does not know but a package may have gives settings with `pending: true` (`ViewSettings.pending`), the id in `design` and the view's own settings (`options`) as they came.
  - Such an id is `isPackageViewId`: the id of a part, `<package>/<part>` by `isPartId`, of a package not reserved, maybe with the name of a plugin's view after a dot.
  - `parseRoute` reads it for `/view/<package>/<part>` (the path's two parts after `/view/`, `viewOfPath`; one part is a view built in, three or more no view), `viewFromPreset` for a preset's `design`.
  - Any other unknown id opens the chooser (link) or the first view (preset) at once; so does the id of a package alone, as an older version wrote it into a link or preset.
- **Written as they came.** While pending, `viewUrl` writes the id and every own setting as it came (`rawOptionsQuery`), and `presetSettings` stores them likewise, so a display's address, and a preset saved again in the chooser meanwhile, keep them.
- **Deciding.** Once `viewPackages.loaded`, `resolvePending(settings, unknown)` gives the settings of the view if it is known now (`pending: false`, own settings kept); else for a preset (`'first'`) the first view, for a link (`'chooser'`) `null`. `resolveRoute(route)` does this for a link: the view, or the chooser with the rest of the link. A layout that is off is not in `GET /api/views`, so it counts as not known.
- **Where.** `main.ts` decides a link at once if the views came in time. Otherwise:
  - `ViewPage` waits, showing the message of a lost connection (`shownScreen` gets no snapshot while pending, the start lights do not show, and the arrow keys and swipes stay where they are). It decides when the views come: the view, the first view for a preset, or for a link `onunknown`, which goes on to the chooser with the link's settings (`/view?…`).
  - `openPreset` (`lib/views/preset.ts`) decides a preset at once when the views are there; `PresetView` hands it on pending otherwise.
  - In the chooser, a preset loaded with a view pending says so (`view_packages.waiting`) and is decided when the views come; choosing another view ends it.
- **Older versions** of SlotPilot know no layouts: a link to one opens their chooser, a preset with one their first view.

### Adding a built-in view

A new view built in is one more name and one more entry; nothing else asks for it by name. The compiler and the tests point at each place that is left out:

1. **The name**: its short name in `builtinViewNames` (`viewIds.ts`), at its place in the order of the arrow keys. Its id is `slotpilot-<name>`, which the prefix already reserves for packages.
2. **The entry** (`directory.ts`): its group and tile in `groupTiles`, its capabilities and Lucide icon in `builtins`, and the row of the table in `directory.test.ts`. It gets **no alias**: an alias is a view's id from before the prefix, and only the ten first views had one, so `aliasedViewNames` stays as it is.
3. **The texts**: `view.design.<name>`, `view.design_tile.<name>` and `view.design_note.<name>` in `ui/src/lib/i18n/en.ts` and `de.ts`, and its `hint` there if it has one.
4. **The sketch** of its tile in `DesignPreview.svelte`.
5. **The adapter**: its module in `builtinModules` (`ui/src/views/builtinViews.ts`), from its design component and the props it reads (`svelteView`, `getters`), with a test in `builtinViews.test.ts`; or, for a view made of blocks, its layout in `builtinLayout` (`ui/src/lib/blockLayouts/builtin.ts`), drawn by `LayoutView` ([Views built in made of blocks](#views-built-in-made-of-blocks)).
6. **The pictures**: its place in the handbook's gallery, `galleryViews` in `ui/scripts/screenshots.ts` (a test holds the gallery to every name), then `pnpm screenshots design-<name>`; and its size and lanes in `ui/scripts/viewshots-lib.ts` if they differ from the TV big screen's, so that `pnpm viewshots` takes it as its own. A comparison then reports its pictures as `NEW`.
7. **The handbook**: its row in "The designs" and its pair in the gallery of `docs/user/src/race-control/race-views.md`, and wherever it acts unlike the others.

## What the frame keeps

`ViewPage.svelte` keeps what every view shares and asks the view's entry, never its id, how it treats it:

- the connection, the login and the menu; sound, announcements and the tones of the start lights; the start lights over the view, the rain and the slide show; the winner, heat, evening, closed day and bracket screens; the phone's lane choice, race control's commands and the replay's notice and bar; the warning of a lost connection and the arming of the chaos button;
- the page's title (`names.title`), whether the page scrolls (only for the `phone` shape, which also leaves room below the view for race control's buttons over it), and how its result screens look over a view (`resultLook`);
- the lanes shown and their choice on the display (`laneChoiceOf` in `host.ts`): a view whose entry picks its lanes (`laneChoice: 'pick'`, the phone) shows those of the link, else those chosen on this display before, and asks with neither; the driver may choose others (`lanes.canChoose`) only when the link gave none and never in a preview, which shows all lanes. Every other view shows the lanes of its link;
- the arming of a view armed first (`arming`, the chaos button: the frame's tap screen, and no arming by the first touch elsewhere), and the warning of a lost connection, which says for a view with lanes that its times stand still;
- its log (`heardLog` in `ui/src/lib/views/host.ts`, at most `LOG_LENGTH` entries), which it hands a view as it is;
- the screen kept on, for every view but a preview (`keepsAwake` in `ui/src/lib/views/preview.ts`, `keepAwake` in `ui/src/lib/keepAwake.ts`, [ui.md](ui.md#a-screen-kept-on)).

Which screen fills the frame is `shownScreen` in `ui/src/lib/views/host.ts`, a pure function of whether there is a snapshot, whether the lanes are being chosen, the entry (`covered`, `controls`), the result screen, the slide and the idle display, the number of lanes shown and whether race control's commands show. In this order:

1. no snapshot: the message that the connection is lost (or that the replayed result is unknown);
2. the phone's lane choice;
3. a view the frame's screens never cover (`covered: false`, the chaos button, the bracket and a layout with the chaos button in any variant): the view;
4. for every other view the frame's screens: the bracket as a result, the evening's plan, the day closed, the slide show, the message that no lane is shown, the winner or a heat's finish;
5. the view.

Where race control's commands show:

- over the view and over the message about the lanes (`overlay`) for views whose `controls` are `overlay` or `phone`;
  - A view must not have values under them, nor under what else the frame lays over it ([The room for what lies over a view](#the-room-for-what-lies-over-a-view)).
- in the footer of the result screens and the slide show, and in the bracket's own;
- in place of the chaos button's button;
- for a layout with a block of commands (`block`), in that block, never over it.

While a view is pending ([Waiting for packages](#waiting-for-packages)) the frame shows the message of a lost connection. `host.test.ts` holds `shownScreen` and `laneChoiceOf` to the frame's choice by the views' names from before the directory, for every view in every state.

A guard test in `directory.test.ts` keeps the views' names out of the rest of the UI:

- **What it reads**: every source of the UI (`ui/src/**/*.ts` and `*.svelte`, its tests apart).
- **What fails**: a comparison of a view's id (`design`, `view`, `id`, also as a property such as `settings.design` or `entry.id`) with the name or id of a view built in, either way round, and a fixed address `/view/<name>`.
- **What is no such comparison**: other things compared with such a word, as a result screen (`result === 'bracket'`), an event (`kind === 'chaos'`) or a race's format (`meeting.format === 'bracket'`); lines of comments may show an address as an example.
- **The four sources allowed** to name the views built in, each listed in the test with its reason:
  - `viewIds.ts` and `directory.ts`, which give them their names and entries;
  - `builtinViews.ts`, which mounts each through its adapter;
  - `DesignPreview.svelte`, which draws each one's sketch.

### The room for what lies over a view

The frame lays over a view, at the top, the small lamps of a pause (`.start-lights`), the notice of a replay and the notice of a lost connection, and at the bottom race control's buttons or the bar of a replay. It measures them and sets on the page's body `--room-above` and `--room-below` (`viewRoom` in `host.ts`: what they take from the window's edge and a gap; 0 while none shows), and `--commands-height`, the height of the buttons or the bar, for the phone.

- **The views.** Every root in `layoutRoots.css` has them as its least `padding-top` and `padding-bottom`, so that the eight views made of blocks lie between them and their parts shrink into the room left; without them they are as before. The result screens (`ResultFrame`) take them the same way. `host.test.ts` holds both to it. One rule for all: whether a view's head is free in the middle depends on the logo, the title and the weather.
- **At the top** the lamps and the replay's notice stand side by side, the lost connection below them. On the phone the lamps stand above the title, the replay's notice below them, but not on a phone on its side; the lost connection stays at the top.
- **The bar of a replay** takes room while it stays (`replayBarStays`): for the display's own replay always, for race control's on every display while it is paused. The bar that only shows while the mouse moves lies over the view, which would jump with every move otherwise.
- **A start moves nothing.** From the countdown until the green is off (`startUnderWay` in `lib/startLights.ts`), when the lights lie large over the view, the view keeps the room it had, also where the buttons go at green and after a pause; then the room goes. The room comes and goes in a quarter of a second (a transition of the two properties on the body), at once with reduced motion.
- In a window up to 800 px high the lamps are smaller and stand in one row.
- A layout out of a package ends above what is at the bottom as well (a transparent border of `.layout` in `LayoutView.svelte`, as its grid has a padding of its own); the lamps and notices lie over its top (a block `start-lights` in every variant shows the lamps instead). A plugin's view keeps the whole window: both lie over it.
- During a run race control's buttons are folded to a low bar that stays, so a view logged in as race control is a little smaller all the time; it shrinks further while they are out.

### The logo

A race view shows one logo: the track profile's, else the logo of the display's theme, else SlotPilot's, each in the version for the colour scheme (light lettering on dark pages). The standard theme has SlotPilot's as its logo.

- **The rule** is `viewLogos(track, theme, scheme)` in `ui/src/lib/views/logo.ts`: `shownLogo` gives its first, `null` when the display hides it; `slotpilotLogo(scheme)` gives SlotPilot's own.
- **Drawing.** `ui/src/views/RaceLogo.svelte` draws it: the track's logo as wide as it is but at most 22 % of the window's width (`22vw`), else `Logo.svelte` (the theme's, else SlotPilot's).
- **A logo that does not load** gives way to the next: the track's to the theme's, the theme's to SlotPilot's (`Logo.svelte`).

Every place in a race view that shows a logo uses `RaceLogo`:

- the heads of the TV big screen, the sports gauges, the chronograph and the lane boards (`TvHeader`, `SportHeader`, `ChronoHeader`, `BoardsHeader`);
- the timing tower's board, the vintage board and the phone;
- the block `logo`, which puts the layout's own image in front;
- the head of the result screens (`ResultFrame`: the winner, heat, bracket, evening and closed day screens and the slides of the slide show).

Other images in views (drivers' photos, cars' images, the slides' own images, the block `image`) are no logo and stay as they are.

The display may hide the logo: the switch **Show logo** in the chooser, stored in links as `track_logo=off` and in presets as `track_logo: false` (`ViewSettings.logo`; the name is from when it was the track's logo alone, and a preset keeps its value). The frame then gives the views no track logo and `showLogo` false (`ViewProps.showLogo`, read by the blocks and views built in from `look.shownLogo !== null`). The chooser offers the switch where a view shows the logo itself (the entry's `logo`) or a winner screen covers it (`showsLogo`).

## The view interface

A race view is shown by the frame around it (`ui/src/views/ViewPage.svelte`), which keeps what every view shares ([What the frame keeps](#what-the-frame-keeps)). What the frame gives a view is one object, `ViewApi`, in `ui/src/lib/views/viewApi.ts`. That file holds only types (among them `ViewId` and `Text`), the version `VIEW_API` and the list of features `VIEW_FEATURES`: no Svelte, no texts of SlotPilot, no commands. It is published unchanged as the interface of the views of plugins ([Views and blocks of plugins](#views-and-blocks-of-plugins)).

A view is a module with `mount(target, view)`, which shows it in `target` (an element the frame owns) and returns a handle with `unmount()`:

- The frame mounts a view only once it has a snapshot, and unmounts it when one of its own screens covers it or another view is chosen. It may mount it again at any time.
- `unmount` takes away all the view added to its target and ends what it started: timers, and the listeners it gave `subscribe` and `onAnnouncement`, by the functions these returned.
- What `mount` or `unmount` throws is caught; the frame goes on ([Mounting](#mounting)).

What `ViewApi` holds, each field read from the frame at the moment it is read:

- `api` (the version), `id` (always the canonical id, also when the link named an older one);
- `snapshot` (never `null` while mounted), `status`, `source` (`live`, `replay` or `sample`), `replay` (how a replay plays: `paused` and `speed`, `ViewReplay`; `null` for the race), `preview` (a preview in a frame acts on nothing) and `connected`;
- `area`: the width and height the view has, in CSS pixels. Today it is the window's inner size; the element the frame mounts into is `display: contents`, so a view still measures itself against `100vw` and `100vh`.
- `lanes`: the lanes shown (counted from 0), whether the frame lets the driver choose others (`canChoose`), and `choose()`, which opens the frame's lane choice;
- `log`: the race events of the shown lanes and of the race that have a text, newest first, at most 12. It is the single source of truth of what a log shows:
  - it empties when a race starts anew, a replay begins or ends, or a replay jumps, and `subscribe` reports that like any other change; there is no reset of its own;
  - an entry keeps `at_ms` (the race clock) as the API writes it, so that the frame hands on its log without mapping it on every change;
- `onAnnouncement(listener)`: every race event of the shown lanes and of the race as it comes, with its text or `null`. The frame gets them from `heardEvents` (`ui/src/lib/views/announce.ts`), whose `heard` holds every event of the lanes beside `entries`, which hold only those with a text. `log` and `onAnnouncement` are only for views that show lanes; for others the log stays empty and nothing is announced;
- `look`: the colour scheme, the language, a `revision` that changes with the scheme, the theme and a preview's theme, `value(name)` for a public design value as computed now (`null` for an internal or unknown one), the theme's logo (`logo`, `null` for SlotPilot's), the track's logo (`trackLogo`, `null` when there is none or the display hides its logo) and the one logo the views built in show (`shownLogo`: the first of `viewLogos`, always an address, `null` only when the display hides it; [The logo](#the-logo));
- `speed`, `ghost` (only for views with a ghost) and `options`, the view's own settings by the description of its entry, each valid value given or else its default (`viewOptions`, see [Own settings in links and presets](#own-settings-in-links-and-presets));
- `plugin`: the plugin the view is of (`ViewPlugin` of `viewApi.ts`: its id, version and settings in effect, taken from the API's `ViewPlugin.settings` of `GET /api/views` without the `null`s), `null` for a view built in or a layout;
- `format`: helpers to write as SlotPilot's views write (`ViewFormat`): `lapTime(ms)` (`formatLapTime`), `raceClock(ms)` (`formatRaceClock`) and `laneName(lane)`, what a view calls a lane in the display's language (`laneLabel`: its driver, else the lane's name, else `Lane n`), so that a plugin's view, which has no `t`, writes them as the views built in do;
- `has(feature)`: whether the interface has the addition `feature` ([The version](#the-version));
- `subscribe(listener)`, which calls the listener after any change of the above, for views without Svelte.

The frame's side is `ViewContext` in `ui/src/lib/views/viewContext.svelte.ts`:

- It reads every field through functions of the frame at each access, without a copy: the snapshot of each tick is handed on as it is, so a view costs no more than the props it had as the frame's child ([Mounting](#mounting)).
- `subscribe` watches the sources in a Svelte effect of its own (`$effect.root`), made with the first listener and ended with the last. Without listeners nothing is watched. The watch is a parameter (`Watch`), so the tests drive it by hand: under Vitest the runes are compiled for the server, where effects never run.
- `onAnnouncement` is a plain list of listeners, which the frame calls through `announce()` with what `heardEvents` heard. A listener that fails is written to the console and does not keep the others from their call.
- `BuiltinViewApi` adds what only the built-in views get and what is never published: `t`, the texts of SlotPilot, and `commands`. Commands are no part of the interface. `commands` (`BuiltinCommands`) holds:
  - `raceControl`: race control's buttons as the frame renders them (a snippet with `locked`), while the frame shows them on this view, else `null`, and never in a preview; the chaos button shows them in place of its button, the bracket at its bottom;
  - `buttons` and `toggleHeld`: the phone's own buttons (`phoneButtons`, `toggleHeldBy` in `ui/src/lib/views/phone.ts`), chaos while a run is under way and pause or resume only for a login as race control, none in a preview or a replay; `toggle()` sends the pause or resume unless it is held back;
  - `chaos()`: calls chaos for everyone, also without a login as before, but never in a preview or while a replay shows (`mayPressChaos`);
  - `error` (why the service refused the last command), `recovery` (a run broken off waits) and `lost` (the frame warns of a lost connection).

  The frame gives the login it acts as (none in a preview), its snippet while the buttons show, the last refusal, its warning and its `send` (`CommandSources`); the context works out the rest at each access. `viewContext.test.ts` holds that chaos goes out without a login and never in a preview or a replay, that pause and resume need race control, and that race control's buttons never reach a preview. A block gets only part of them (`blockCommands`, [The blocks of commands](#the-blocks-of-commands)).

### Own settings in links and presets

A view's own settings are those its entry describes (`settings`, a form description), of the kinds `viewSettingKinds` allows ([An entry](#an-entry)). Those built in have none, so nothing of this shows for them today; a Vitest gives a test entry settings of every kind and takes them through links, presets and back (`options.test.ts`). The code is in `ui/src/lib/views/options.ts`:

- `ViewSettings.options` holds them as texts by key, unchecked, as the link or preset gave them. They are kept whatever view is shown, so the arrow keys and swipes step on with them, and come back with the view that describes them.
- A link carries them last, as `o.<key>=<value>` (`linkOptions` reads them, `optionsQuery` writes them, the value encoded). A key of another form is dropped on reading; of a key given twice the first counts.
- A preset holds them in the field `options`, an object of texts (`presetOptions` reads it, taking numbers as texts too). A preset without it, as all saved before, has none.
- While the view is pending ([Waiting for packages](#waiting-for-packages)), all are written as they came. Otherwise written, to a link and to a preset alike, are only the keys the view shown describes, of the kinds a view may have, whose value is valid and not the default (`writtenOptions`). So a view without own settings gets the link and the preset it had before, character for character, and a preset has `options` only when there is something in it. An older SlotPilot ignores the field and the parameters.
- The view gets the values by its description (`viewOptions`): a number as a number, a switch as `on` or `off`, an invalid or missing value as the default, fonts, images and secrets never from a link. A switch is written only where it is not its default, so `o.<key>=off` for one that is on unless told otherwise.
- The chooser shows a section for them only for a view that has a field (`hasOwnSettings`), with `DescribedForm.svelte`, numbered after the display options. Its form is made anew for each view chosen and each preset loaded; what it held goes into the options (`formOptions`), an empty, invalid or default value dropping its key.

## Blocks

A block is a small view in one field of a layout: a clock, the standings, the lane cards, an image. A layout places blocks on a grid; each block is a module like a view and gets the view's interface with what belongs to its field. This part covers the contract, the context per block and the directory of the blocks. These follow in their own sections:

- the layout format ([The layout format in the UI](#the-layout-format-in-the-ui)) and the drawing ([Drawing a layout](#drawing-a-layout));
- the 43 blocks built in: race, times, extras, design and commands ([The blocks of the race](#the-blocks-of-the-race) and the sections after it);
- the eight views built in that are made of blocks ([Views built in made of blocks](#views-built-in-made-of-blocks)).

### The block interface

`ui/src/lib/views/blockApi.ts` holds the contract, like `viewApi.ts` only types, published unchanged for the blocks of plugins:

- `BlockModule` has `mount(target, block)`, which returns a `ViewHandle`, as a view's module does. `target` is the element of the block's field, which the frame owns; it may unmount and mount the block again at any time (another layout, another variant of it, a screen covering it). What `mount` and `unmount` throw is caught; the field then stays empty.
- `BlockApi` extends `ViewApi`. Five fields are the block's own:
  - `area`: the area of its field in CSS pixels, not the window's;
  - `unit`: the CSS pixels of one design pixel. A layout is drawn for a size of reference and scaled to the screen, as the TV big screen is today with `--v`; the field's element has the unit as the custom property `--v` too;
  - `options`: its own settings in the layout, by the description of its entry, each valid value given or else its default;
  - `plugin`: the plugin the block is of, `null` for a block built in (also in a view of a plugin);
  - `pluginData`: what the service part of the block's own plugin published last. It is always `null` in this version, which runs no plugin code in the service ([plugins.md](plugins.md#what-a-later-version-runs)), and always `null` for a block built in.
- Everything else (`snapshot`, `status`, `log`, `lanes`, `look`, `speed`, `ghost`, `onAnnouncement`, …) is the view's, so every block of a layout sees the same race.
- A guard test (`blockApi.test.ts`) holds the file to `import type` from `viewApi.ts` and the forms only, to types without any value, and to no commands and no login.

### The context of a block

`BlockContext` in `ui/src/lib/views/blockContext.svelte.ts` is the frame's side, one per block of a layout. It is made from the view's interface as a built-in view gets it (`BuiltinViewApi`, the frame's `ViewContext`) and the block's sources (`BlockSources`: `area`, `unit`, `settings` (the entry's description), `options` (as the layout gives them, unchecked), `plugin`, `pluginData`, and for a block built in `image`, `commands` (what its entry gives, `none` unless given) and `controls` (where the view has race control's buttons, `overlay` unless given), functions read at every access):

- It overrides `area`, `unit`, `options`, `plugin`, `pluginData` and `commands` and hands on all else of the view without a copy: the snapshot of each tick is the view's object, and `lanes` and `look` are the very objects of the `ViewContext`. Its `commands` are those of the view that its entry gives (`blockCommands`), so a block that gives none gets none, whatever the login. `onAnnouncement` is the view's, so a block hears the race events the frame hands the view.
- `options` come from `blockOptions` (`options.ts`): a layout holds a text, a number or yes or no per key; a value of the field's kind that is valid counts, anything else gives the default, and keys the description does not name are ignored. So a layout that names a setting a block does not know, or one of the wrong kind, still shows the block.
- `subscribe` watches the view's sources (`track()` of `BuiltinViewApi`, which only views built in get, no part of the interface) and the block's own in one watch, made with the first listener and ended with the last (`Subscribers`, which the `ViewContext` uses too). The watch is a parameter, as for the view.
- A block built in gets `BuiltinBlockApi` (in `viewContext.svelte.ts`): the interface with `t`, `commands` and `login`, the same as a built-in view gets (`BuiltinViewApi`), and `image`.
  - `image` is where the image the layout gives the block is served (the source `image` of `BlockSources`, `null` without one). Only the blocks `image` and `logo` may name an image, an image of the layout's own package; a plugin's block has its own files and gets no `image`.
  - `login` is what the display is logged in as (`race_control`, `admin` or `null`, always `null` in a preview), read from the frame's `CommandSources.role`; it lets a layout show a missing block to administrators only.

### The directory of the blocks

`ui/src/lib/views/blockEntries.ts` has an entry per type of block (`BlockEntry`), and everything that asks about a block asks there by its type (`blockEntries()`, `blockEntry(type)`; `null` for a type there is no block of, which a layout shows as an empty field rather than as an error):

- `type`, `kind` (`builtin` or `plugin`) and, for a plugin's block, `plugin`, the id of its plugin (`<package>/<part>`), and `source`, where its module is served (`PluginModuleSource`);
- `names`: `title` and `note` as a `Label` (`lib/i18n.ts`), either a text of SlotPilot by its key (`{key}`) or a text of a package (`{text}`, one for every language or one per language);
- `group` in the editor's palette (`race`, `times`, `extras`, `design`, `commands`, `plugin`), `icon`;
- `settings`, of the kinds a view's own settings may have, `switch` among them;
- `size`: the smallest field it fits in and the one it gets when placed, in cells of the grid (columns, rows);
- `lanes` (it shows lanes and follows those of the display) and `commands` (`none`, `chaos` or `race_control`).

The types have two forms that never meet, since only a plugin's has a dot:

| Block | Form | Examples |
|---|---|---|
| built in | `a-z 0-9 -`, starting with a letter, at most 40 (`isBuiltinBlockType`) | `clock`, `lane-cards` |
| of a plugin | `<package>/<plugin>.<name>`: the plugin's id as a part's id is (`isPartId`, each part of `a-z 0-9 -` that may start with a digit), a dot, and a name of `a-z 0-9 -` that may start with a digit, at most 40 (`pluginBlockType`) | `club/board.wind`, `3d-board/board.wind` |

`isBlockType` holds for both forms; whether there is such a block is `blockEntry`'s question. The blocks of plugins come after those built in once the page has the views of packages (`putPluginBlockEntries`, which `registerPackageEntries` in `directory.ts` calls; [Views and blocks of plugins](#views-and-blocks-of-plugins)). Like the lookups of the views, `blockEntries()` and `blockEntry(type)` read the revision of the entries as state, so a layout drawn and the editor's palette follow.

The blocks built in, by group:

| Blocks of | Types | Section |
|---|---|---|
| the TV big screen | `header`, `lane-cards`, `footer` | [The TV big screen made of blocks](#the-tv-big-screen-made-of-blocks) |
| the timing tower | `tower-list`, `tower-side` | [The timing tower made of blocks](#the-timing-tower-made-of-blocks) |
| the driver cockpit | `cockpit-cards` | [The driver cockpit made of blocks](#the-driver-cockpit-made-of-blocks) |
| the cockpit in columns | `cockpit-columns`, `track-power` | [The cockpit in columns made of blocks](#the-cockpit-in-columns-made-of-blocks) |
| the sports gauges | `sport-header`, `sport-dials` | [The sports gauges made of blocks](#the-sports-gauges-made-of-blocks) |
| the chronograph | `chrono-header`, `chrono-watches` | [The chronograph made of blocks](#the-chronograph-made-of-blocks) |
| the vintage board | `vintage-board`, `vintage-clock` | [The vintage board made of blocks](#the-vintage-board-made-of-blocks) |
| the lane boards | `boards-header`, `lane-boards`, `boards-footer` | [The lane boards made of blocks](#the-lane-boards-made-of-blocks) |
| the race | `clock`, `laps`, `standings`, `start-lights`, `status`, `logo` | [The blocks of the race](#the-blocks-of-the-race) |
| times, analysis and the kinds of race | `last-laps`, `best-laps`, `lap-chart`, `sectors`, `ghost`, `best-notice`, `fuel`, `tires`, `heat-plan`, `bracket`, `evening`, `series` | [The blocks of times and of the kinds of race](#the-blocks-of-times-and-of-the-kinds-of-race) |
| design (besides `logo`) | `text`, `image`, `time-of-day`, `signup-qr`, `ticker` | [The blocks of design](#the-blocks-of-design) |
| commands | `chaos-button`, `race-control`, `phone` | [The blocks of commands](#the-blocks-of-commands) |

Their modules are in `ui/src/views/builtinBlocks.ts` ([Drawing a layout](#drawing-a-layout)); a test holds the two lists to the same types, and another the starter layout to blocks there are.

The service checks the same forms in a layout package (`layout_file::is_block_type`, [extensions.md](extensions.md#layouts)); a test there reads `BUILTIN_BLOCK_TYPE` and `PLUGIN_BLOCK_NAME` from this file, so the two stay in step.

## The layout format in the UI

A layout is a part of a package, its id `<package>/<part>` ([extensions.md](extensions.md#layouts) has the format and the service's rules). The UI's side of it is in `ui/src/lib/blockLayouts/` (not `lib/views/layout.ts`, which sizes the grids of lane cards):

- `format.ts`: the types of a layout as the service reads and writes it, every value of a grid given (`LayoutFile`, `Variant`, `PlacedBlock`, `SettingValue`), the limits (`MAX_GRID`, `MAX_BLOCKS`, `MAX_SPACING`, `MAX_SETTINGS`, `MAX_SETTING_TEXT_CHARS`, `IMAGE_BLOCKS`), the variants in their order (`variantNames`) with the size each is made for (`referenceSizes`: 1600 × 900, 900 × 1600, 390 × 844), `presentVariants(layout)`, and `starterLayout()`, a fresh copy of the starter layout, imported from `schemas/examples/extension.v1.layout-starter.json`, the file the service reads too. A test reads the limits and sizes from `layout_file.rs`, so the two stay in step.
- `validate.ts` mirrors the service's rules so that an editor has its answer at once:
  - `layoutProblems(layout, at = 'layout')` names every problem, each with the reason and field the service gives (`layout.variants.wide.blocks[3].x`), in the order the service checks, so the first is the one the service would answer. Settings come in the byte order of their keys, as the service checks them; nothing more is checked of a block whose type is of no form. Where a grid's size is no valid one, its blocks are checked against the largest grid only.
  - `readLayout(value)` is a copy as the service writes it back (every value of a grid given, empty `settings` left out), or `null` if a rule is broken.
  - What is no rule: what a block understands. `blockOptions` takes care of its settings, and a type there is no block of leaves its cells empty.
  - Tests: they hold every example (`extension.v1.layout*.json` and `invalid-layout-*`, also as whole manifests through `manifestProblems`) and the same table of rules as the service's `each_rule_is_told_with_its_reason_and_field`; whether an image is in the package only the service can tell.
- `render.ts`: drawing a layout as a grid.
  - `variantFor(area, layout)` gives the variant a screen shows and its name: `wide` when the screen is at least as wide as high, otherwise `phone` under 600 pixels wide (`PHONE_WIDTH`) and `tall` above; a variant the layout lacks falls back to `tall`, then `wide`.
  - `gridStyle(name, variant)` is the CSS of the grid's element: `--v` as `min(100vw / W, 100vh / H)` for the variant's size of reference (a layout always fills a whole page, as the TV big screen does), the columns and rows (`auto` for those of `fit_columns` and `fit_rows`, `minmax(0, 1fr)` for the others), and padding and gap in design pixels.
  - `cellStyle(block)` places a block on its cells (`grid-column`, `grid-row`); blocks are drawn in their order, so a later one lies over an earlier one.
  - `layoutCapabilities(layout)` is what a layout can do as a race view, the capabilities of a view's entry: those of the TV big screen, except:
    - where race control's commands show, the lanes and the warning of a lost connection, when every variant has a block of commands ([The blocks of commands](#the-blocks-of-commands));
    - `ghost` when a variant has the block `ghost`, `cockpit-cards`, `cockpit-columns`, `lane-boards` or `phone`;
    - `startLights: 'block'` when every variant has the block `start-lights` (the frame then shows no start lights over the layout; a variant without the block would otherwise show none).

    A type there is no block of counts as none.
- `builtin.ts`: `BuiltinLayout {layout, arrangement, root?}`, the layout of a race view built in with an internal mark of how it is drawn: `grid` like any layout, or `stack`, its blocks as the children of the view's old root (`root`) with its old styles, so that the page keeps its elements and styles and the view its look to the pixel.
  - The mark never goes into a package: a package's layout is always drawn as a grid, and one that names `arrangement` or `root` is refused (`unknown_value`).
  - `layoutToCopy(builtin)` is the layout alone, as a copy of its own, for a copy as a layout of one's own, which draws as a grid.
  - `builtinLayout(name)` gives the layout of a view built in by its short name, `null` for one not made of blocks; the directory has it as the entry's `layout`.

## Mounting

`ViewPage.svelte` shows a view mounted through its interface in `ui/src/views/ViewHost.svelte`, in the place of the view in the frame's screens:

- `ViewHost` is an element of the frame with `display: contents`, so the view lays itself out against `100vw` and `100vh` as a child of the page, pixel for pixel as before. It lives as long as the view shows: a screen of the frame that covers the view takes it away, and with it the view.
- It hands the module and the interface to `ViewHosting` (`host.ts`), which mounts the view in the element. Another module or interface (the arrow keys stepped to another view) unmounts the view shown first and then mounts the next; the same again mounts nothing, so a view is never mounted twice.
- A module may be loaded first (`DeferredModule`, a plugin's: `load(view)` gives it): `ViewHosting` loads it and mounts it once it came, unless another module was shown or the place left meanwhile. A module that does not load is a failed mount.
- Should `mount` throw, the error goes to the console, what the view left in the element goes too, and `ViewHost` shows the message `view.failed` ("This view cannot be shown.") in the view's place; the view is not tried again until another view is chosen or the place was left. Should `unmount` throw, the error goes to the console, the element is emptied, and the next view is mounted all the same. The frame goes on either way: sound, menu and its own screens.
- The frame has one `ViewContext` for its life. What `heardEvents` heard goes to the log (`heardLog`) and to the view's listeners (`announce`). Its sources are the frame's own state:
  - the snapshot shown (a replay's moment or the race), the status, and `viewSource` (`live`, `replay`, or `sample` for the replay of result 0);
  - the lanes shown, the lane choice (`laneChoiceOf`) and the log;
  - the colour scheme and language, the rain's key of the look as `revision`, and the display's logo and the track's;
  - the speed, the ghost, the entry's description of its own settings and the options of the link or preset;
  - how the replay plays (`replay`) and the plugin of the entry (`pluginView.plugin`);
  - the window's inner size, followed by the window's `resize` (`bind:innerWidth`, `bind:innerHeight`);
  - for the commands of the views built in: its login, race control's buttons, the last refusal, its warning of a lost connection and its connection (`CommandSources`).

The views built in are modules made by `ui/src/views/builtinViews.ts`, with the two helpers of `ui/src/views/mounting.ts`, which the blocks built in use too:

- `svelteView(Component, props)` makes a design component a module: `mount` calls Svelte's `mount` with `props(view)` and `unmount` Svelte's `unmount`. The design components are unchanged.
- The props are getters (`getters`) over the interface: each reads the interface when the component reads the prop, and the interface reads the frame's state, so the component follows the snapshot, the lanes, the log and the language as it did as the frame's child, without a copy. `t` is the frame's function, which reads the language at each call.
- `builtinView(id)` gives the module of a view. The map of the modules is checked to have every view built in when compiled (`satisfies Record<BuiltinViewName, …>`):
  - the eight views of a grid: `LayoutView` with the view's layout from the directory and the interface it is given, which hands it to its blocks ([Views built in made of blocks](#views-built-in-made-of-blocks));
  - the phone: snapshot, how a replay plays, lanes, speed, ghost, `t`, with its buttons from `commands`, chaos and pause or resume, and the lane choice when `lanes.canChoose`;
  - the chaos button: snapshot, `t`, whether a replay shows, chaos, race control's buttons, the run to recover and the lost connection;
  - the bracket: `BracketScreen` in its own look, the track logo and race control's buttons at its bottom.
- `builtinViews.test.ts` mounts them with a fake Svelte `mount`:
  - each gets the props it read as the frame's child (the eight views of a grid their layout and the interface);
  - the props follow the interface (read from the phone and the bracket);
  - the commands of the phone and the chaos button go out as `commands` allows;
  - the race events the frame hears reach the log of the TV's foot and of the tower's column, each mounted over the interface its view was given, as its layout mounts it. No picture of the race views shows a log; see "Comparing the race views" in [building.md](building.md).

## The race clock between snapshots

The service sends the race about ten times a second. Printed as it comes, `Snapshot.elapsed_ms` would show some tenths twice and leave others out: snapshots are held up on the way or come several at once, and a track's controller may count in coarse steps. So the views built in, their blocks and the race page show a race clock that runs on by the browser's own clock and follows the snapshots:

- **For a component:** `runningClock(snapshot, replay)` in `ui/src/lib/views/runningClock.svelte.ts` gives `elapsedMs`, to be used wherever the race clock is written, in place of `snapshot.elapsed_ms`: `raceClock(snapshot, elapsed)`, `clockFace` of the block and of the vintage clock, and `ViewTextData.elapsedMs` for the placeholders `clock`, `time_driven` and `time_left` (`showsRaceClock`). `snapshot` gives `null` while the component shows no clock.
- **What it costs:** `elapsedMs` changes with each tenth, so only what reads it is worked out anew, and the page changes only where the text does. Frames are asked for only while the clock moves (`ClockDisplay`); a page in the background gets none, and its clock moves with the snapshots.
- **Whether it runs** is the snapshot's `race_clock_running`: the core's `Race::clock_runs` (also of a practice, a qualifying run and a heat), in a replay `Segment::clock_runs_at`. In a pause that depends on the race profile (`race_clock`). Standing, the clock shows the service's time to the millisecond, also in a paused replay.
- **Where it is** (`RunningClock` in `runningClock.ts`, tested with a clock of the tests' own):
  - of the snapshots of the last 2 s the one least held up counts, as a late one only says too little;
  - a small error is eased away by running up to 10 % faster or slower, so the clock never turns back while it runs, also when the state changes to a pause it runs on in;
  - it jumps when the race clock is more than 500 ms ahead (at the race's own speed) or was put back by as much (a jump of a replay), on another run or heat, between the race and a replay, and when the clock starts or stands;
  - a replay's `speed` counts; the blocks get it as the prop `replay`;
  - it runs on for at most 1 s without another time of the race clock, then stands;
  - it stays a millisecond short of a time limit until the service has reached it, so a countdown never shows `00:00` too soon.
- **Only for show.** Times that count (laps, results, the race events' `at_ms`) come from the service as they are. Views and blocks of plugins get `elapsed_ms` as the service sends it, with `race_clock_running`. The laps under way have a clock of their own (`RunningLaps`), and the winner screen shows the time of a run that is over.

## Drawing a layout

`ui/src/views/LayoutView.svelte` draws a layout as a race view: it is given the layout (`DrawnLayout`: a package's `LayoutFile` or a view's `BuiltinLayout`), the view's interface as a built-in view gets it, and the modules of the blocks by type (by default the blocks built in, `builtinBlock`, then those of plugins, `pluginBlockModule`). What it draws comes from `layoutDrawing(layout, view.area)` in `ui/src/lib/blockLayouts/hosting.ts`, which is pure and tested without a DOM:

- the variant for the screen (`variantFor`), and the CSS pixels of a design pixel (`unit`): the screen against the variant's size of reference, the same value as `--v`;
- the arrangement: a layout of a package is **always a grid**, whatever else it names; only a layout built in marked `stack` is drawn as a stack;
- a cell per block, in the variant's order (a later one lies over an earlier one), each with a key of its own (arrangement, variant, place in the list and type). The keys stay while the screen only changes its size; a turned screen shows another variant and so other keys, and every block of the old variant is unmounted and those of the new one mounted.

A **grid** is an element filling the page (`100vw` × `100vh`, `border-box`, the view's font and page background) with `gridStyle` (with `--v`, the tracks, padding and gap):

- Each block's field is a cell (`cellStyle`) with `min-width: 0; min-height: 0; overflow: hidden; position: relative`, so a block never makes its cell larger than the grid gives, except in a row or column of `fit_rows` or `fit_columns`, which takes its content's size.
- Inside the cell, the block's element is a flex column filling it, with `--v` in pixels (`unit`); so a part made as a child of a view's column, like the lane cards with `flex: 1`, fills its field as it did there.
- The block's `area` is the cell's size, measured with a `ResizeObserver`.

A **stack** is the view's old root, an element of the class `root` names, and the blocks' elements are its children with `display: contents`. The page then has the same elements and styles as the view had as one component, and the view looks the same to the pixel.

- The root's styles are global ones of that class, in `ui/src/views/layoutRoots.css`, which `LayoutView` loads.
- `designValues.test.ts` holds each such root to the page background, as it holds the roots of the other views, and to a class no other component of the UI has, as a global rule would style that element too.
- A block of a stack has no field of its own: its `area` is the view's, and it inherits `--v` from the root, which sets it for the variant's size of reference.

Each field is a `ui/src/views/BlockHost.svelte`, which makes the block's `BlockContext` and mounts the module through `BlockHosting` (`hosting.ts`), as `ViewHost` mounts a view through `ViewHosting`:

- The context gets the block's area, the unit, its entry's description of settings, its settings in the layout, the commands its entry gives, and where the view's entry has race control's buttons, which `LayoutView` reads from the directory by the view's id.
- Another block in the same field unmounts the one before; leaving the field unmounts it.
- What `mount` or `unmount` throws goes to the console (“A block failed to mount”) and empties the field; a plugin's block is loaded first, and one that does not load fails the same way. A block that failed is not tried again until another is to be shown; the other blocks and the frame go on.

The blocks built in are modules made by `ui/src/views/builtinBlocks.ts` with `svelteView` and `getters` (`mounting.ts`), as the views built in are, over the block's interface; each block's props are in its section ([The blocks of the race](#the-blocks-of-the-race) and the sections after it, and the views made of blocks). `builtinBlock(type)` gives a module, `null` for a type there is none of.

`builtinBlocks(svelte, series, signup, runName)` takes how the block `series` reads a series, how `signup-qr` reads the sign-up (`SignupReader`, `lib/blocks/signupQr.ts`) and how `text` reads the name of the run (`RunNameReader`), the service's API by default.

`LayoutView` takes the files of a package's layout too (`files`, `LayoutDetail.files`: the address of each file by its path in the package, none for a layout built in) and hands them to each field:

- `BlockHost` gives the block the address of the image the placed block names (`blockImage(block, files)` in `hosting.ts`: `null` for a block without an image or one the package does not serve), as the source `image` of its context.
- With `onmeasure`, which only the layout editor's preview gives, a grid reports where it drew its columns, rows and fields whenever that changes ([extensions.md](extensions.md#previews-of-other-extensions)).

## The blocks of the race

The blocks a layout of one's own is made of first, built in, in `ui/src/views/blocks/` (the components) and `ui/src/lib/blocks/` (their logic and settings, tested with Vitest). Each reuses the pieces the views built in show the same thing with, so the same thing looks the same on every display:

| Block | Group | Shows | Lanes | Settings (all switches, default) | Props |
|---|---|---|---|---|---|
| `clock` | race | the race clock: the time left where the run has a time limit, else the time so far (`raceClock`, `clockText`), the caption of what it counts, a bar of the time done and on the right of the time the weather as the TV's head shows it (`WeatherBanner`, nothing while dry and quiet; `clockFace`) | no | `caption` on, `progress` on, `weather` on | snapshot, how a replay plays, options, `t` |
| `laps` | race | the leader's laps, in a race over laps with the laps to drive after them, or the laps to go (`lapCount`) | no | `caption` on, `to_go` off | snapshot, options, `t` |
| `standings` | race | the standings as a list, leader first, of the lanes shown (`viewRows`): place, the lane's colour, the driver (`DriverName`, one line) and the columns switched on, with a heading; best laps in the colours of the lane cards, the gap (or the spread of a consistency race, `raceGapText`) only in a race, the finish and the marks of a knock-out race (`FinishMark`) in the gap's place, the laps wider once a line has a metre lap; a narrow field leaves out the columns that give way first (`fittingColumns`: the last lap, then in a race the best lap, else the laps; `fittingChoice` below), and a tall, narrow one puts the numbers below the name, two rows a line with the lane's colour beside both and no heading of the name (`fittingStandings`, `fittingRows` below), never without columns | yes | `laps`, `last`, `best`, `gap`, all on | snapshot, lanes, options, `t`, area, unit |
| `lane-cards` | race | the cards of the TV big screen (`LaneCards`), one per lane shown | yes | `pictures` (photo and car), `tiles` (best lap and gap with penalties and pit stops), `gauges` (tank and tires), all on | snapshot, lanes, speed, `t`, `parts` (worked out once per change of its settings, `readOnce`, as every card reads it) |
| `start-lights` | race | the start lights of the start mode (`StartLightsPanel` in the size `fill`) and below them the start marks of the lanes shown (`LaneStartMark` after the lane's name in its colour, `laneStart` as in the lane blocks, so the ready marks only in setup; `startLightsShown`) | yes | `dark` on (the lamps unlit while nothing is lit), `marks` on | snapshot, lanes, options, `t` |
| `status` | race | the race's state as the badge of the TV's head (`StateBadge`), with what matters most on top: a chaos switch holding the race, the finish once the first driver of a race has it (a chequered dot), the end (`raceStatus`) | no | none | snapshot, `t` |
| `logo` | design | the one logo of a race view (`RaceLogo`: the track's, else the theme's, else SlotPilot's), with the image the layout gives the block in front of it | no | `display` on, `track` on | snapshot, track logo, whether the logo shows, image, options |
| `header` | race | the head of the TV big screen (`TvHeader`), each part switched: the logo, the session, the weather, the state, the race clock (`headerParts`) | no | `logos` (the logo; the key from when it showed two), `session`, `weather`, `state`, `clock`, all on | snapshot, how a replay plays, track logo, whether the logo shows, options, `t` |
| `footer` | race | the foot of the TV big screen (`TvFooter`), each part switched: the fastest lap, the newest race event, the track (`footerParts`) | no | `fastest`, `event`, `track`, all on | snapshot, log, options, `t` |

- **Settings.** The fields are described with SlotPilot's texts in every language as their labels (`messageText`, `switchSetting` in `lib/blocks/settings.ts`), the same form as a package's field, so the layout editor shows them as it shows a plugin's.
  - A block reads them from `options` (`isOn`), so a layout without settings shows a block as the table's defaults say.
  - The TV big screen's layout gives its cards, its head and its foot none, so they show every part as before; a part switched off is left out of the element, which keeps its place and look (`{#if}` only).
- **Sizes.** The blocks of a single value or a list (`clock`, `laps`, `standings`) are a card in the surface colour (`BlockBox.svelte`, corner and padding in design pixels as the boxes of the timing tower, with the shared look of a caption, a bar of progress and a note of what there is nothing to show of now, `.block-note`).
  - It and the fields of `start-lights`, `status` and `logo` are size containers: the content sizes itself to the field (`cqw`, `cqh`), the standings by their size in `em` as every list of a block ([below](#the-blocks-of-times-and-of-the-kinds-of-race)).
  - A caption is never lower than its text (`flex: none`); in a low field what does not fit reaches into the padding instead.
  - In a row of `fit_rows` these blocks have no height of their own.
- **Shared pieces.** `StateBadge.svelte` is the badge of the TV's head, made a component for both (the dot's size its own, `--dot`); `StartLightsPanel.svelte` got the size `fill` and `dark` (`darkLamps` in `lib/startLights.ts`); the views built in look as before.
- **What is still the frame's.** The start lights over the whole screen stay the frame's and show over a layout too unless the display switches them off, or every variant of the layout has the block `start-lights` (`startLights: 'block'` in its entry).

## The blocks of times and of the kinds of race

The blocks of times and analysis (group `times`) and the extras of the kinds of race (group `extras`), built in as the blocks of the race are: components in `ui/src/views/blocks/`, logic and settings in `ui/src/lib/blocks/`, all settings switches. Each shows what a view built in or race control shows of the same thing, with the same pieces:

| Block | Group | Shows | Lanes | Settings (default) | Props |
|---|---|---|---|---|---|
| `last-laps` | times | the latest laps of each lane shown (`Standing.recent_laps_ms`, at most six), in the order of the race, newest first and bold, marked as the driver cockpit marks them (`recentLaps`: the fastest of all lanes, the own best, a slow lap); as many laps as keep the text at least 60 % as large as with one (`fittingLaps`), in a tall, narrow field below the name (`fittingLapRows`) | yes | `marks` on | snapshot, lanes, options, `t`, area, unit |
| `best-laps` | times | the best lap of each lane shown, fastest first, its place among every lane (equal times share it) and the gap to the fastest (`bestLapRows`, `formatDelta`), in the colours of the lane cards; a narrow field leaves out the gap (`fittingGap`, `fittingChoice`), and a tall, narrow one puts the times below the name (`fittingBestLaps`) | yes | `gap` on | snapshot, lanes, options, `t`, area, unit |
| `lap-chart` | times | the lap times of the lanes shown over the laps, a line per lane in its colour, drawn as the analysis draws them (`timeScale`, `timeTicks`, `lapTicks`, `lapX`, `timeY` of `lib/lapTimeChart.ts`, which `analysis.ts` hands on), with the axes of times and laps | yes | `axes` on | snapshot, lanes, options, `t` |
| `sectors` | times | in practice and qualifying, the sectors of the lap under way of each lane shown (from `lap_clock.splits_ms`, `sectorTimes`), those not yet driven of the lap before faded, and below them those of the best lap (`best_sectors_ms`); a sector as fast as the best of every lane's best lap in the fastest lap's colour, as fast as the own best lap's in the personal best's | yes | `best` on | snapshot, lanes, options, `t` |
| `ghost` | times | the ghost bar of the driver views (`GhostBar`) of each lane shown, in lane order; says so when the display has the ghost off or the run is no practice or qualifying (`ghostNote`) | yes | none | snapshot, lanes, ghost, `t` |
| `best-notice` | times | a new track record, fastest lap or (if wished) personal best, large, for ten seconds after its race event came (`heardNotice`; a lesser notice does not take the place of a greater one shown); in between the fastest lap of the run, muted | no | `personal` off, `fastest` on | snapshot, options, `t`, `heard` |
| `fuel` | extras | the tank of each lane shown (`FuelBar`), the pit stops (`pitBadge`) and below, smaller, what the cockpit says (`fuelHint`, where the lane refuels); a narrow field leaves out the pit stops (`fittingPits`, `fittingChoice`), and a tall, narrow one puts the tank below the name (`fittingFuel`); a run without fuel says so | yes | `hint` on, `pits` on | snapshot, lanes, options, `t`, area, unit |
| `tires` | extras | the tires of each lane shown (`TireBar`, the type alone without wear) and above them the weather as the TV's head shows it (`WeatherBanner`); a tall, narrow field puts the tires below the name (`fittingTireRows`); a run without tires (neither tire wear nor rain) says so | yes | `weather` on | snapshot, lanes, options, `t`, area, unit |
| `heat-plan` | extras | the heats of a race in heats or the runs of a qualifying by turns (`heatsOf`), a line each, as race control's heat plan has them (`heatTitle`, `heatStatus`, `entrantName`): title, state, the drivers beside their lanes' colours; the heat under way or next stands out | no | `driven` on (the heats driven) | snapshot, options, `t` |
| `bracket` | extras | the tournament bracket (`BracketTree` in its display look, the columns `bracketOf` gives, which the view `bracket` uses too), its design pixels those of a field of 1200 × 700 (`--v` from the field's size) | no | none | snapshot, `t` |
| `evening` | extras | the race evening under way as the screen between its sections shows it (`nextSectionText`, `planOf`): what comes next, then each section with its state | no | `next` on, `done` on (the sections driven) | snapshot, options, `t` |
| `series` | extras | the table of the series of the race evening (`Snapshot.series_choice`), read without a login from `GET /api/series/{id}` (`load`) again whenever the series, its round or the race's state changes (`seriesWanted`); at most ten lines, the drivers of the lanes the display chose among them and standing out, or in a series of teams their saved teams (`winnerRows`, `ownCompetitors` by the series' `kind`), under the series' name and round (`seriesTitle`) | no | `title` on | snapshot, lanes, options, `t`, `load` |

- **Lists.** The blocks of lines (`standings`, `last-laps`, `best-laps`, `sectors`, `fuel`, `tires`, `heat-plan`, `evening`, `series`) are each a `BlockList.svelte`: a box at the top of the field whose lines (`.list-line`, a heading `.list-heading`) have columns of fixed widths in `em` and the name taking what is left.
  - `lib/blocks/list.ts` gives `listTemplate`, `listSize` and the widths of the place, the lane's colour, a lap time and a count of laps; the text is as large as lets the list fit the field, at most 40 design pixels (`MOST_TEXT`). `listRoom` and `listText` work that size out in CSS pixels from the block's area and unit, for a block that picks its columns or rows by it (`fittingLaps`, `fittingColumns`, `fittingGap`, `fittingPits`, `fittingTireRows`; the standings, the last and best laps, the tank and the tires get the area and unit as props).
  - Every list grows with its field: its lines below the heading share the height the heading leaves, from 1.7 up to 2.6 `em` a row (`MOST_LINE_EM`), so a few lines in a high field get larger text and higher lines rather than a small list at the top. A list that already fills the height keeps lines of 1.7 `em`.
  - `fittingChoice` picks the columns of a list that has some to leave out, from all to the fewest: all where the text is 24 design pixels with all (`ENOUGH_TEXT`), else as few left out as keep the text at least 85 % (`KEEP_SHARE`) as large as with all that give way left out.
  - A line may have two rows (`.two`, counted twice in `lines` of `BlockList` and by `rows` of `listText`): the name spans its column and those after it, the lane's colour stands beside both rows, and the block puts an empty cell in each free column before the numbers of the second row; the rows of a line stay together in its middle. The name needs only what the columns below it leave of its least width (`spanningName`).
  - `fittingRows` takes two rows a line where the text of one row is smaller than 24 design pixels (`ENOUGH_TEXT`) and that of two, with what fits them, is at least 1.25 times (`CLEARLY_LARGER`) as large, never before the field is measured: the standings, the last and best laps, the tank and the tires do so in a tall, narrow field, and keep one row in wide strips and with many lines.
  - The shared classes of a line's cells (`.place`, `.lane`, `.name`, `.number`, `.fastest`, `.personal`, `.slow`, `.dim`, `.out`) hold for the cells only, not for what a cell holds, so a driver's name (`DriverName`) or a tank keeps its own look.
  - A list may give the name more room (`name`, the evening's titles).
- **What a block keeps.** A snapshot carries only the latest laps and the splits of the lap under way. `lap-chart` keeps the laps it has seen since it was mounted (`followLaps`: at most the latest 50, starting again with a new run, a replay going back or laps missed; it numbers the laps by `Standing.timed_laps`, so a lap penalty or laps added by hand shift no time); `sectors` keeps the splits it saw of the lap under way, to tell the last sector of a lap once it is done (`followSectors`). Both start empty when mounted again.
- **No way back to the directory.** `blockEntries.ts` takes each block's settings from `lib/blocks/`, and the directory of the views reads `blockEntries.ts` (a layout's capabilities), so nothing a block's logic imports may import `directory.ts`, not even in a roundabout way (as `lib/views/ghost.ts` does directly and `lib/analysis.ts` through `menu.ts` and `route.ts`): the chart's axes are in `lib/lapTimeChart.ts` for that, and the block `ghost` asks `sectorsRun` which runs have the lap under way.
- **Race events.** `best-notice` hears the view's race events through `heard`, the block interface's `onAnnouncement`, and stops when unmounted.
- **What the frame still decides.** The ghost shows only where the display has it on: a layout with the block `ghost`, `cockpit-cards`, `cockpit-columns` or `lane-boards` offers it (`layoutCapabilities`), and the block `ghost` says so otherwise. The frame's screens (the bracket as a result between duels, the evening's plan, a heat's finish) still cover a layout as they cover every view its entry lets them cover (`covered`; never one with the chaos button), so the blocks `bracket` and `evening` show while the race runs.

## The blocks of design

The blocks of the group `design`, built in as the others are (components in `ui/src/views/blocks/`, logic and settings in `ui/src/lib/blocks/`). Their settings are of other kinds than switches too: a text, a choice and a number, described with `textSetting`, `choiceSetting` and `numberSetting` and read with `textOf`, `chosen` and `numberOf` (`lib/blocks/settings.ts`), each valid value given or else the default, as `blockOptions` hands them on.

| Block | Shows | Settings (default) | Props |
|---|---|---|---|
| `logo` | see [The blocks of the race](#the-blocks-of-the-race); it shows the first that loads of the image the layout gives it, the track's logo and the theme's (else SlotPilot's). `display` allows the image and the theme's logo, `track` the track's (`logosShown`), so a layout saved when the block showed two logos side by side keeps its settings and shows the first of those it allowed; the display's switch of its logo hides the track's and the theme's, not the layout's image | `display` on, `track` on | snapshot, track logo, whether the logo shows, image, options |
| `text` | the club's own words (`textShown`): the text of the display's language (`text_de`, `text_en`, one per language of `languages`) where given, else the common one (`text`), at most 500 characters each, line breaks kept; in a size of design pixels (`TEXT_PIXELS`, so it has a height of its own in a row of `fit_rows`), aligned, on the page or in a box in the surface colour as the TV's foot; with placeholders filled in live (below) | `text` empty, a text per language empty, `size` `title` (of `small`, `text`, `title`, `large`), `align` `left` (of `left`, `center`, `right`), `box` off | snapshot, options, language, `t`, source, preview, `load` |
| `image` | the image the layout gives the block, whole (`contain`) or filling the field (`cover`, `imageFit`); it lies over its field (absolute), so it takes the height the other blocks give a row of `fit_rows`; without an image, or when it cannot be loaded, nothing | `fit` `contain` | image, options |
| `time-of-day` | the time on the display's clock in its language, as large as the field allows, as the race clock's block (`BlockBox`), the date above it if wished (`timeOfDay`); it reads the clock again when the time shown changes (`nextChange`) | `seconds` off, `date` off | options, language |
| `signup-qr` | the QR codes of the guests' sign-up as the slide show shows them (`SignupPoster`), sized to the field: the Wi-Fi's first if one is set and wished, then the sign-up page's | `wifi` on | status, preview, options, `load`, `t` |
| `ticker` | a band of the newest race events of the view's log (`tickerItems`), newest first in the colour of the TV's newest event, in the look of the TV's foot; when wider than the band they run from right to left (`tickerRuns`), twice in a row so the band shows no gap, at 120 design pixels a second (`tickerSeconds`), not with `prefers-reduced-motion`; without events it says so (`blocks.ticker.none`) | `count` 5 (1 to 12), `move` on | log, options, unit, `t` |

- **Images of the package.** `image` and `logo` get the address of their image from `BuiltinBlockApi.image` ([Drawing a layout](#drawing-a-layout)); whatever draws a layout hands the files with it, so a preview of a draft hands those of the draft (`previewDetail` in `lib/layoutEditor.ts` gives them).
- **The sign-up.** `readSignup(api, page)` in `lib/blocks/signupQr.ts`, the default `SignupReader` of `builtinBlocks.ts`, reads what the codes show:
  - **What it reads.** A display learns of an opening from the status (`Status.signups.open`) and reads what the codes carry, the key and the Wi-Fi's name, from `GET /api/signup/codes` without a login (`Api.signupCodes`, `null` while closed), together with the address phones reach the service at (`GET /api/display-address`, `linkBase`, as the slide show's links).
  - **When.** It reads when mounted and whenever the status says the codes changed (`signupReadKey`, from `Status.signups.revision`: an opening, also one with a new key while open, the Wi-Fi, the closing; `signupWanted`: `read`, or `closed` while closed), and a read that failed again every `SIGNUP_RETRY_MS` (15 s) until one works (`followSignup`). The codes show whenever the sign-up is open, whatever the slide show's settings (its sign-up slide decides only about the slide); while it is closed the field stays empty.
  - **Preview.** A preview shows the codes of an example opening (`SAMPLE_SIGNUP`).
  - **Imports.** The parts besides the component are in `lib/blocks/signupQr.ts`, which imports no route (`linkBase` comes from `lib/displayAddress.ts`): `lib/signup.ts`, which `SignupPoster` uses, reaches `route.ts` ([No way back to the directory](#the-blocks-of-times-and-of-the-kinds-of-race)), so only the component may.
- **Languages.** The texts of a layout's settings are single texts; the block `text` takes one per language as settings of their own, so a layout shown on displays in several languages can say the same in each.
- **Placeholders in a text.** The block `text` fills in placeholders by the rules of a certificate's texts (`ui/src/lib/placeholders.ts`):
  - **Syntax.** `{name}`, `{name|format}`, `{t:word}`, `{{` and `}}`; a line whose values are all empty is left out.
  - **Vocabulary.** `ui/src/lib/blocks/textPlaceholders.ts` holds `VIEW_PLACEHOLDERS` (`session`, `kind`, `heat`, `event`, `location`, `evening`, `lap`, `laps`, `laps_left`, `clock`, `time_driven`, `time_left`, `time_of_day` with `seconds`, `date` with `short` and `weekday`, `leader`, `fastest_lap`, `fastest_driver`, `weather`) and `VIEW_WORDS` (the words of `{t:…}`, each a message in the display's language).
  - **Shared with certificates.** Names the certificates have too (`event`, `location`, `date`, and the words `date`, `race`, `driver`, `team`) mean the same and are the same messages; a test holds them to it.
  - **Filling.** `filledViewText(text, data)` fills a text from `ViewTextData` (the snapshot, `t`, the language, the display's clock and the name of the run), each value as the block that shows it alone writes it (the session as the TV's head, the laps as the block `laps`, the times as the race clock, the time of day as `time-of-day`, the weather as the head's banner).
  - **Before the first lap.** `leader`, `fastest_lap` and `fastest_driver` stay empty before a lap is driven, the names being the team's, else the driver's, else the lane's.
  - **Texts saved before.** A text without braces shows as written, untouched. A text whose braces break the rules (one without its partner, a placeholder or word the vocabulary does not know) shows whole as written too, as every text did before placeholders came, so a stored text with a stray brace keeps its look; the layout editor names the problem at the field (`textProblem`) but saves it. No layout of SlotPilot, example or picture's fixture holds a brace in a text.
  - **Live.** The component fills the text anew with each snapshot (only a text with a brace is filled at all), and one that shows the race clock with each tenth of it ([The race clock between snapshots](#the-race-clock-between-snapshots)). Where it shows the time of day or the date (`textTicks`) it reads the display's clock again when what it shows changes, every second with `time_of_day|seconds`, else every minute, with `nextChange` of the block `time-of-day`, never per frame.
  - **The name of the run.** The name race control gave the run is in no snapshot (its `next_run_name` is the name of the next run, which a run renamed on its result no longer matches): where a text names `event` on the race itself (`runNameWanted`: not in a preview or a replay, which show the race profile's name), the component reads it with `load`, the `RunNameReader` of `builtinBlocks.ts` (`GET /api/run` without a login, `null` without a run), when mounted and again whenever the state of the race changes; a name given later during a run shows from the next change of state.

## The blocks of commands

The blocks of the group `commands` give commands. The chaos button and the phone are the views of those names (`ChaosView.svelte`, `PhoneView.svelte`, the same components with `block`, which fills the field instead of the screen: no page background or padding of their own, the phone scrolling in its field, the chaos button's label sized to the field); race control's buttons are a bar of their own (`RaceControlBlock.svelte`, the frame's snippet as the views show it, `ViewCommands.svelte`, in the middle of the field). None has settings.

| Block | Gives (`commands`) | Lanes | Props |
|---|---|---|---|
| `chaos-button` | `chaos`: chaos for everyone, also without a login, never in a preview or a replay; race control's buttons in its place where the layout has them there | no | snapshot, `t`, replay, `onchaos`, `commands`, recovery, lost, `block` |
| `race-control` | `race_control`: race control's buttons, shown only with a login as race control or administrator; the field stays empty without one | no | `commands` |
| `phone` | `race_control`: chaos for everyone, pause and resume only with race control's login, and the lane choice of the interface (`lanes.canChoose`, `lanes.choose`) | yes | as the phone view, with `block` |

- **Rights hang on the login, not on the layout.** `BlockContext` gives a block the view's commands through `blockCommands(commands, gives, controls)` in `viewContext.svelte.ts`:
  - a block whose entry gives `none` gets no commands at all;
  - one of `chaos` gets chaos (and the view's own checks: no chaos in a preview or a replay) and race control's buttons only where the layout has them in place of the chaos button (`controls` `chaos`);
  - one of `race_control` gets every command, race control's buttons only where the layout has them in a block (`controls` `block`).

  What the view's commands give still follows the login (`phoneButtons`, `raceControl` only while the frame shows the buttons), so a layout never grants a right. `viewContext.test.ts` holds each case.
- **Where race control's commands show** (`layoutCapabilities`, `controls`), by the blocks every variant has, since the directory's entry is one for all variants and a variant without the block would leave race control without its buttons:
  - `race-control` in every variant: `block`. The buttons are in that block, never over the layout (`shownScreen`), and at any time while race control is logged in, also during a run (`showsRaceCommands`), as on the race page: they cover nothing. The keys work as on other views (`keyCommand`). A chaos button there stays a chaos button.
  - else the phone in every variant: `phone`, as the phone view: the frame's buttons over the layout, folded without a pause of their own beside the phone's pause and resume; its lanes are picked on the display (`laneChoice: 'pick'`) and a lost connection sounds during a run (`lostConnection: 'during_run'`).
  - else the chaos button in every variant: `chaos`, as the chaos view: race control's buttons take the chaos button's place while nothing runs, not during a countdown or while a chaos switch is on, and there are no keys; a lost connection always sounds (`lostConnection: 'always'`). There is no arming screen: the first touch arms the page, as on other views.
  - Whichever it is, a layout with the chaos button in any variant is never covered by the frame's screens, as the chaos view (`covered: false`): no winner, heat, slide show or message about the lanes lies over the button, and it has no slide show (`slideshow: false`).
  - otherwise `overlay`, as the TV big screen: race control's buttons lie over the layout, folded during a run, and a block `race-control` in some variant stays empty.
- **Commands from plugins' blocks** do not exist yet: a plugin's block gives `none`.

## Missing blocks

A layout may name a block there is none of: a type no block has, or a plugin's block whose plugin was deleted, switched off or is too old. That is no error. The block's field stays empty (`BlockHosting` in the state `missing`), and the rest of the layout shows.

- An administrator logged in on the display (`login` is `admin`) sees a small puzzle icon in the field's top right corner, with the title and label “Block missing: <type>” (`view.block_missing`). Nobody else sees anything, so a display without a login never shows a hint.
- In a preview there is no hint: `login` is always `null` there, and `blockHint` gives `null` for a preview too; the layout editor marks the block itself.
- A block that fails (`BlockHosting` in the state `failed`: it threw when it mounted, or a plugin's module did not load) leaves its field empty too. An administrator logged in sees the same mark with “Block failed: <type> (see the log of its plugin)” (`view.block_failed`); `blockHint(state, login, preview)` in `hosting.ts` gives `missing`, `failed` or `null`.

## Views built in made of blocks

Eight views built in are made of blocks: the TV big screen, the timing tower, the driver cockpit, the cockpit in columns, the sports gauges, the chronograph, the vintage board and the lane boards, which were made of them from the start. They share:

- **No component.** There is no component of the view any more. Its module (`builtinViews.ts`) mounts `LayoutView` with the view's layout, `builtinLayout(name)`, which is also its entry's `layout` in the directory.
- **Drawn as a stack** in the view's old root, as a global rule in `layoutRoots.css` (the whole window, the padding, the flex direction and gap, the font and the page background). The parts are its children, each in a field with `display: contents`, so the page has the same elements and styles as when the view was one component, besides those fields, and `pnpm viewshots` shows it unchanged.
- **One variant.** The layout has only the variant `wide`; on an upright screen or a phone it is drawn the same, as the view was.
- **Copied** as a layout of one's own, it is a grid of 12 × 12 cells with the view's measures (table below). In a grid the size of a design pixel is that of the 1600 × 900 reference, so a copy looks like the view but is not the same to the pixel, as it is drawn as a grid.
- **What the view can do** stays its entry's (rain, slide show, logo, the frame's overlay of race control's commands, and the rest); the layout does not change it.
- **Props.** Each part gets its props from its block's interface, which hands on the view's without a copy: the snapshot, the lanes, the speed, the track logo, whether the logo shows, the log and `t` follow the frame as before.
- **Tests.** `builtin.test.ts` holds each layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout (for the TV big screen and the timing tower also the race events the frame hears to the foot and to the column).

| View | Root (stack) | Stack | Blocks | Copy (12 × 12 grid) |
|---|---|---|---|---|
| TV big screen | `.tv` | one pixel of a 1600 × 900 draft (`--v`), flex column with gap | `header`, `lane-cards`, `footer` | padding 32 and 40, gap 24; head in the first row and foot in the last, both of their content's height (`fit_rows: [0, 11]`), cards in the ten rows between |
| timing tower | `.tower` | one pixel of a 1280 × 800 draft (`--v`), flex row with gap | `tower-list`, `tower-side` | padding 28, gap 24; board in the first eleven columns, the column beside it in the last, of its own width (`fit_columns: [11]`) |
| driver cockpit | `.cockpit` | padding 2 % of the window's shorter side, flex column | `cockpit-cards` | padding 18 (2 % of the shorter side of 1600 × 900), cards in all cells |
| cockpit in columns | `.columns-view` | padding and gap 1.5 % of the width or 2 % of the height, flex column | `cockpit-columns`, `track-power` | padding and gap 18 (2 % of 900); bar in the last row, of its height (`fit_rows: [11]`), columns in the eleven above |
| sports gauges | `.sport` | one pixel of a 1600 × 900 draft (`--v`), padding 28 and 40, flex column with gap 20 | `sport-header`, `sport-dials` | padding 28 and 40, gap 20; head in the first row, of its height (`fit_rows: [0]`), dials in the eleven below |
| chronograph | `.chrono` | one pixel of a 1600 × 900 draft (`--v`), padding 24 and 40, flex column with gap 16, `overflow: hidden` | `chrono-header`, `chrono-watches` | padding 24 and 40, gap 16; head in the first row, of its height (`fit_rows: [0]`), watches in the eleven below |
| vintage board | `.vintage-view` | one pixel of a 1600 × 900 draft (`--v`), padding 28 and 40, flex row with gap 24, the board's paper and ink, `overflow: hidden` | `vintage-board`, `vintage-clock` | padding 28 and 40, gap 24; board in the first eleven columns, race clock in the last, of its own width (`fit_columns: [11]`) |
| lane boards | `.boards-view` | one pixel of a 1600 × 900 draft (`--v`; upright of 1125 × 1300), padding 15, flex column with gap 12, the chequered flag, `overflow: hidden` | `boards-header`, `lane-boards`, `boards-footer` | padding 15, gap 12; head in the first row and foot in the last, both of their content's height (`fit_rows: [0, 11]`), boards in the ten rows between |

All parts are blocks of the group `race` without settings of their own, except the TV big screen's `header` and `footer` and the `lane-cards`, whose settings are in [The blocks of the race](#the-blocks-of-the-race).

## The TV big screen made of blocks

The TV big screen was the first view built in made of blocks ([Views built in made of blocks](#views-built-in-made-of-blocks)). Its three parts are in `ui/src/views/blocks/`:

- `TvHeader.svelte`, the block `header`: the view's head (`header.view-head`), the logo and the session's title on the left, the weather, the state and the race clock on the right (snapshot, how a replay plays, track logo, whether the logo shows, `t`, and as a block its settings, every part on by default);
- `LaneCards.svelte`, the block `lane-cards`: the grid of the lanes' cards (`.cards`), one card per lane shown, in lane order (snapshot, lanes, speed, `t`);
  - Each card is drawn in pixels of a draft (`--u`) and scaled to its slot, in one of two forms (`lib/views/laneCard.ts`). The broad form is the draft of 640 × 540 with the lap beside the last lap, scaled by the slot through container units (`min(100cqw / 640, 100cqh / 540)`, 650 high with both pictures above the name up to 8 : 5), as before. It has room for one bar and one line below the gap's value; cards that hold more (both bars, consumption lines, penalties and a pit stop below the gap) get a higher draft, so that nothing is cut, and their unit in pixels (`--u` inline).
  - The upright form is a draft 512 wide with the pictures above the name and the lap above the last lap, larger; it is as high as what the cards hold needs (`uprightHeight` of `CardContent`: pictures, speeds, tiles with the most lines below the gap of any card, the bars of tank and tires and their consumption lines), so all cards get one size. `cardForm` takes it where it makes the card larger, as for one to three lanes side by side on a wide screen, and gives its unit in pixels (`--u` inline).
  - A card upright, or broad in a slot higher than it needs, spreads its parts over its height (`.spread`, `justify-content: space-between`), so that no empty band is left below them.
  - The grid is measured (a `ResizeObserver` on `.cards`, with its gap): `cardGrid` tries the columns `gridColumns` gives and fewer, and of the cards within 5 % of the largest takes those leaving the fewest cells empty, then those in the most columns. On a wide screen that keeps the usual columns; on a screen standing up two or three lanes stack below each other. Until it is measured, the cards are broad in the usual columns.
  - In a card the tires' type stands 1.4 times the size of the text of the bars, so that it reads from afar.
- `TvFooter.svelte`, the block `footer`: the view's foot, the fastest lap, the newest race event for ten seconds (one that came after it was mounted, `footerEvent`, so the event shown before a result screen or the slide show covered the view does not come again) and the track's name (snapshot, log, `t`, and as a block its settings, every part on by default).

In the stack each part lays itself out as a child of the root's column: the cards take the room left (`flex: 1; min-height: 0` on `.cards`), the head and the foot their own height. The parts read `--v` from the root and set no size of the whole page themselves.

## The timing tower made of blocks

The timing tower's two parts ([Views built in made of blocks](#views-built-in-made-of-blocks)) are in `ui/src/views/blocks/`:

- `TowerList.svelte`, the block `tower-list`: the board (`.board`), the logo, the session, the track, the weather and the state above the standings as a table, leader first, of the lanes shown, and the legend of the lap colours below (snapshot, lanes, speed, track logo, whether the logo shows, `t`, and the block's `area`).
  - It works out its columns and the lines of the names for its area (`towerColumns`, `nameLines` in `lib/views/tower.ts`); in the tower that is the window, as before.
  - Up to eight rows grow to fill the board, at most 1.75 times their draft height (`rowSizes`, `--grow`). What they show grows with them as far as the columns have room, the name keeping its wanted 200 draft pixels (`scale`, `--r`; the columns are worked out at that scale); the name, the place and the lane grow further, up to 1.3 times (`--n`), so that on a screen standing up the last name stays readable. Dense rows do not grow.
  - All rows are equally high, as high as the fullest needs, and shrink together where the board has less room. A cell whose lines are still too high or too wide for its row, the gap with its notes (penalties, pit stops) and the tank with the tires, is then drawn smaller by itself (`fitAlone` in `lib/fit.ts`, the largest share it fits at), so nothing is cut off. In dense rows and in a window up to 800 px high the notes stand side by side.
  - The laps' column is wider while a row shows a metre lap ("48,007", by the digits of the longest, `metreLapWidth`), and the column of tank and tires is headed by what it shows (`fuelHeading`: fuel, tires or both).
  - Copied into a grid, it is the area of its field, which only sizes the columns, as the name takes what the others leave.
- `TowerSide.svelte`, the block `tower-side`: the column beside it (`aside`), the race clock, the fastest lap and the race events, newest first, each in a box (snapshot, how a replay plays, log, `t`). It is at least as high as its field (`min-height: 100%`), which changes nothing in the tower, where it stretches to the row anyway, and fills its field in a grid.

In the stack the board takes the room left (`flex: 1`), the column beside it its own width. Its draft is 1280 × 800, so a copy, drawn at the 1600 × 900 reference, is a little smaller than the tower and may leave out the interval sooner.

## The driver cockpit made of blocks

The driver cockpit is made of one part ([Views built in made of blocks](#views-built-in-made-of-blocks)): its old root's only children are the cards of its lanes, one per lane shown, whose number the layout cannot know.

- **The part** is `ui/src/views/blocks/CockpitCards.svelte`, the block `cockpit-cards`, with lanes: a panel per lane shown with only that driver's values (snapshot, lanes, speed, the display's ghost, `t`).
  - The panels are in a grid of its own (`.cards`) of the columns and rows `cockpitGrid` gives for their number and the grid's measured size, with the old gap of 2 % of the window's shorter side. Each panel scales with its own size (`--u` from its container), as before.
  - A panel has two shapes: wide, the cards beside the last lap (a draft of 1224 × 744, `COCKPIT_WIDE`), and tall, the cards below it in two columns (680 × 1000, `COCKPIT_TALL`; class `tall` on the grid). `cockpitGrid` tries every number of columns that leaves no whole column empty and takes the one whose panels come out largest in the better of the two shapes, more columns only when that is more than 5 % larger: on a 16:9 screen one lane wide, two and three lanes tall side by side, four two by two wide, five to eight in two rows of tall panels; on an upright screen the lanes one below the other. Before the grid is measured it assumes 1600 × 900.
  - A wide panel with five cards or more beside the last lap (in any lane, `:has()`) shares the width half and half, the cards in two columns and the last lap a little smaller (150 instead of 180 design pixels), so that the cards need not shrink much.
  - The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills the root's padding box in the cockpit and its field in a grid.
  - Above the grid, while it rains or a change comes (`weatherBanner`), the weather once for all lanes: the views' state pill (`WeatherBanner`), centred, as far from the panels as they are apart. Its room counts as the grid's for `cockpitGrid` (`cockpitFieldHeight`), so that the panels keep their arrangement when it comes and goes. The cards of a lane have no weather of their own; each lane keeps its tires.
  - What the frame lays over the cockpit (the lamps of a pause, the notices, race control's buttons, the bar of a replay) counts as the grid's as well: `.cockpit` in `layoutRoots.css` gives what it takes from the cards as `--room-over`, which a hidden element of the part measures. The panels shrink into the room left but keep their places, the same with and without race control's buttons. In a layout's field nothing is counted: there the room at the bottom may still change the arrangement of a copy.
  - The cards beside the last lap (`DriverCards`, the track power below them) never make a panel higher: its body is one row of the height the panel leaves (`minmax(0, 1fr)`; tall, a column in which the last lap keeps its height and the cards take the rest), and the cards are drawn smaller as a whole when they do not fit it, all lanes at one size so that they line up (`fitCards` with a `FitGroup` of the view, `lib/fit.ts`: it sets `--fit`, by which the cards' design pixel is multiplied, and `--fit-height`, the height of the highest, which tall panels give the cards of every lane so that the last laps line up). Nothing is cut off, whatever the tank, the tires and the penalties add.
- **The stack.** The grid of the cards, which the root was, is the part's own. The page has the root and the cards' grid where it had the root alone, which lays out the cards the same.
- **A copy** looks like the cockpit on a screen of the 1600 × 900 shape; on another the margin differs a little.
- **The ghost.** The cockpit's entry shows it (`ghost`), and a layout with the block `cockpit-cards` offers it too (`layoutCapabilities`), as the cards show the ghost bar under the last lap where the display has it on.

## The cockpit in columns made of blocks

The driver cockpit in columns is made of its old root's two children ([Views built in made of blocks](#views-built-in-made-of-blocks)):

- `cockpit-columns` (`ui/src/views/blocks/CockpitColumns.svelte`), with lanes: a column per lane shown with the cockpit's values (snapshot, lanes, speed, the display's ghost, `t`).
  - The columns are in a grid of its own (`.columns`) of as many columns side by side as `laneColumns` gives for their number, with the old gap of 1.5 % of the window's width or 2 % of its height, the smaller. Each column scales with its own size (`--u` from its container), as before.
  - The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the bar leaves of the root in the view and its field in a grid.
  - The number of columns (`--columns`) is set on the grid itself, where the root had it; nothing else reads it.
  - The cards below the recent laps (`DriverCards`, `.extras`) take the room the laps leave above their fewest (two); when even that is too little, they are drawn smaller as a whole, all lanes at one size (`fitCards`, as in the driver cockpit), never cut off. They are as high in every lane (`--fit-height`), so that the laps line up, and in two columns in a column wider than 11 : 20 (a container query; the car ahead and the speed across both), as few lanes on a wide screen leave. A gap too long for half of the column, where the car ahead stands beside the speed, is set smaller.
- `track-power` (`ui/src/views/blocks/TrackPower.svelte`): the bar of the track power (`trackState`) and the state of the run, and on the right the weather's pill (`WeatherBanner`, on the page's colour) while it rains or a change comes, once across its width (snapshot, `t`), as high as its text. The columns have no weather of their own.

A copy looks like the view on a screen of the 1600 × 900 shape; on another the margin differs a little. The ghost: the view's entry shows it (`ghost`), and a layout with the block `cockpit-columns` offers it too (`layoutCapabilities`), as the columns show the ghost bar under the last lap where the display has it on.

## The sports gauges made of blocks

The sports gauges are made of their old root's two children ([Views built in made of blocks](#views-built-in-made-of-blocks)):

- `sport-header` (`ui/src/views/blocks/SportHeader.svelte`): the view's head (`header.view-head`), the logo and the session's title on the left, the weather, the state while the run is not running and the race clock on the right (snapshot, how a replay plays, track logo, whether the logo shows, `t`). It is the TV's head in a smaller size (the logo 44 design pixels high instead of 56) with the plain state pill of `app.css`, so it stays a block of its own rather than the block `header` with settings.
- `sport-dials` (`ui/src/views/blocks/SportDials.svelte`), with lanes: a card per lane shown with the lap time dial, the fuel gauge and the lap count on flip digits (snapshot, lanes, speed, `t`).
  - While the run has rain, the type of the tires (`TireType.svelte`, `typeShown` in `lib/tires.ts`) stands beside the position, without a wear bar.
  - The cards are in a grid of its own (`.cards`) of as many columns as `gridColumns` gives for their number, all dials on one scale around the fastest lap (`lib/views/sport.ts`).
  - Each card scales with its own size (`--u` from its container) and has three forms by its shape, as before.
  - The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the head leaves of the root in the view and its field in a grid.

## The chronograph made of blocks

The chronograph is made of its old root's two children ([Views built in made of blocks](#views-built-in-made-of-blocks)):

- `chrono-header` (`ui/src/views/blocks/ChronoHeader.svelte`): the view's head (`header.view-head`), the logo, the session's title, the state while the run is not running and the weather on the left, the legend of the marks on the watches (the best lap, the last lap) on the right (snapshot, track logo, whether the logo shows, `t`).
  - It is smaller than the TV's head (the logo 36 design pixels high, the state and the weather's pill at 16) and has a legend instead of the race clock, so it is a block of its own rather than the block `header` with settings.
  - The smaller pills are a rule of the block now, no longer of the root.
- `chrono-watches` (`ui/src/views/blocks/ChronoWatches.svelte`), with lanes: a stopwatch per lane shown (snapshot, lanes, speed, `t`).
  - While the run has rain, the type of the tires (`TireType.svelte`) follows the driver's name.
  - A watch much higher than wide (its slot at most 4 : 5, as with three lanes side by side on a wide screen), whose size the width decides, has a second form by a container query: the driver's line larger, the lane's name under it instead of the line of times, and below the watch the last lap, best lap and speed in large figures (`.readouts`), the three in the middle of the slot's height.
  - The watches are in a grid of its own (`.watches`) of as many columns as `gridColumns` gives for their number, all at the same pace (`lib/views/chrono.ts`, which also times the lap under way in the browser, `RunningLaps`).
  - A lap whose start the watches did not see, as on a display opened during a run, they take from the snapshot's timing of it (`Standing.lap_clock.running_ms`), at once or with the first snapshot that has it (opened during a pause, or a lap that a pass after a pause only started), else work it out when all laps so far are in `recent_laps_ms` (at most six).
  - In a race (`kind` `race` or `mini`) `running_ms` is the race's own timing of the lap ([racing.md](racing.md#the-lap-under-way)), so at a resume the watch takes it again: a lap the race profile keeps through a pause has the pause in it, as its lap time will, and one it drops shows "–" until the next pass starts timing. In practice and qualifying the watch goes on at a resume from where it stood.
  - The hands move every `TICK_MS` (50 ms) only while the run is under way (`watchesTick`); at rest they stand, drawn anew by the next snapshot.
  - The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the head leaves of the root in the view and its field in a grid.

## The vintage board made of blocks

The vintage board is made of its old root's two children ([Views built in made of blocks](#views-built-in-made-of-blocks)):

- `vintage-board` (`ui/src/views/blocks/VintageBoard.svelte`), with lanes: the board (`.main`) with its badge on top (the session and the state while the run is not running, no lettering of the program's own), the weather and the logo (snapshot, lanes, speed, track logo, whether the logo shows, `t`).
  - Below it is a panel per lane shown with the driver, the place and the gap, a meter of the last lap against the driver's own average, the tank meter and the laps on flip digits, in a grid of its own (`.panels`) of the columns `panelColumns` gives for their number. Each panel scales with its own size (`--u` from its container), as before.
  - A panel much wider than its draft of 1176 × 363 (from 1660 : 363, as with three or four lanes one under another on a wide screen) has a second form by a container query, on a draft 1780 wide, so the height still decides its scale: the driver wider and larger, and the laps (`.laps`) a row of the flip digits, larger, and the best lap and speed beside them (`.counter`, `.stats`), spread over what the meters leave.
  - Nothing of a panel is cut off at its right: the flip digits (`--digit`) are as large as in the draft while the count's digits fit beside the meters, else smaller, and the best lap and the speed wrap before the value. `--left` is what the driver and the meters (`--meters`) leave of the panel's width.
  - While the run has rain, the type of the tires (`TireType.svelte`) stands on a small plate of the board, ringed in brass, beside the lane's number (`--tire-type` the board's ink).
  - The board takes the room left in the root's row (`flex: 1`) and fills its field in a grid, as a column.
  - It sets the board's ink (`--vintage-ink`) itself, the colour it has from the root in the view, so that a copy keeps it.
- `vintage-clock` (`ui/src/views/blocks/VintageClock.svelte`): the race clock beside it (`aside.board`), its dial of the time or laps done (`clockFace` in `lib/views/vintage.ts`), the time or laps as numbers and the fastest lap (snapshot, how a replay plays, `t`), drawn smaller together where they are too high for it (`fitAlone`). It is at least as high as its field (`min-height: 100%`), which changes nothing in the view, where it stretches to the row anyway, and fills its field in a grid.

Both keep the board's palette (`--vintage-*`) and read no leader colour; the winner screen in the vintage look (`resultLook`, `.screen.vintage` in `ResultFrame.svelte`) and the bracket's prop `vintage` are as before.

- **Its own root class.** The view's root was `.vintage`, which is also the class of the winner screen in the vintage look; as a global rule it would style that screen too, so the stack's root has the class `vintage-view`, and the page is otherwise the same.
- **Paper and ink.** The root sets the board's paper as the page background (`--page-bg: var(--vintage-bg)`, so no background image of a theme shows) and its ink.
- **A copy** lies on the page background of the theme, not on the board's paper.

## The lane boards made of blocks

The lane boards are a grey board per lane with a light field per value. Their three parts are in `ui/src/views/blocks/`:

- `boards-header` (`BoardsHeader.svelte`): the track's name, the weather while the run has any (also that it is dry), the track record (`Snapshot.track_record_ms`, [ui.md](ui.md)) and the logo (snapshot, track logo, whether the logo shows, `t`).
- `lane-boards` (`LaneBoards.svelte`), with lanes: the boards (snapshot, lanes, speed, ghost, `t`).
  - **Rows** (`ui/src/lib/views/laneBoards.ts`): `boardContent` says what the run uses (gap, ghost, fuel, tires, penalties, pit stops, driver changes), `boardRows` which rows follow from it. All boards have the same rows, each with a share of the height (`rowHeight`), so they line up across the lanes, also where only one lane has something to show. A lane without a driver keeps its board with empty fields.
  - **Size**: `boardGrid` takes the grid of columns and rows that draws the boards largest in the block's measured field, and gives CSS pixels per design pixel (`--u`). A board much wider than high, as of a single lane on a wide screen, stands in two halves (`splitRows`).
  - **Narrow** from six lanes on (`NARROW_LANES`): no car's image, no speed of the best lap, the tires by their symbol, three recent laps instead of four, the gap and the pit stops in rows of their own.
  - The tank and the tires are a `BoardMeter.svelte`, whose text turns light where the bar lies under it.
  - The lap under way is timed as in the chronograph (`RunningLaps`), but written only ten times a second.
- `boards-footer` (`BoardsFooter.svelte`): the track power, the fastest lap, the newest race event, what runs with its state, and the race clock, under a line of the run's progress (snapshot, how a replay plays, log, `t`). Upright the news stand below the rest.

They have a palette of their own (`--boards-*`, internal design values) and read no leader colour; a theme gives them its fonts and its logo.

- **Shared marks.** `.boards-part` in `layoutRoots.css`, the class of each part, gives the marks, bars and pills they share with the other views (`FinishMark`, `LaneStartMark`, `GhostBar`, `TireType`, `WeatherBanner`) the boards' colours.
- **The flag.** The root sets the chequered flag (`flag-light.svg`, `flag-dark.svg`) as the page background (`--page-bg`), so no background image of a theme shows. It is one still image, drawn once.
- **A copy** lies on the page background of the theme, not on the flag.

## Views and blocks of plugins

A plugin ([plugins.md](plugins.md)) brings views and blocks as JavaScript modules of its package. The UI takes them from `GET /api/views` (`ViewPackages.plugins`, each the API's `ViewPlugin`, `Schemas['ViewPlugin']`: `id`, `name`, `version`, `api`, `features`, `checksum`, `base`, `views`, `blocks`, `settings`), which lists only the plugins that run (on, their package's plugins approved) and have no problem. A plugin's `id` is `<package>/<part>`.

- **Into the directories.** `registerPackageEntries` in `directory.ts` puts the views and blocks of plugins into the directories:
  - **Left out:** a plugin whose `api` is not `VIEW_API` or that needs a feature not in `VIEW_FEATURES` (the service refuses such a plugin already; a page of another version of SlotPilot keeps the same rule); a view or block whose own settings break the rules (`settingsFit`); a view with a reserved id; a block whose type is not of its plugin.
  - **A view's entry:** its id (`PluginView::view_id`: the plugin's id `<package>/<part>`, or `<package>/<part>.<name>`), `kind: 'plugin'`, its title as `{text}` for title and tile, its note or `view_packages.plugin_note`, group `plugin`, the icon `puzzle`, its `shape`, `lanes` and own `settings`, otherwise what the TV big screen can do (rain only with lanes), and `pluginView` (`PluginModuleSource`: `plugin` `{id, version, settings}`, `base`, `module`).
  - **A block's entry:** its `type`, `kind: 'plugin'`, title and note as `{text}`, the group `plugin` of the palette, the icon `puzzle`, its settings, size and lanes, `commands: 'none'` (a plugin's block gives no commands), `plugin` and `source`.
  - **Order:** the views come after the layouts, the blocks after those built in (`putPluginBlockEntries` in `blockEntries.ts`, which counts on `directory.ts` to raise the revision, so nothing reachable from `blockEntries.ts` imports the directory of the views).
  - **Waiting:** a link or preset to a plugin's view waits for the packages as one to a layout does: `isPackageViewId` (`route.ts`) takes `<id>.<name>` too.
- **Loading.** `PluginModules` in `ui/src/lib/views/pluginModules.ts` (one per page, `pluginModules`) loads a module with the browser's `import()` from `base` + `module`, the address of its package's files by their checksum (`/api/extensions/<package>/v/<checksum>/web/board.js`, [plugins.md](plugins.md#serving-a-plugins-files)).
  - A new version of the code is a new address, and relative imports stay within the version. The content security policy lets the module in as the service's own (`'self'`).
  - A load fails when the import fails, when it takes longer than `PLUGIN_LOAD_DEADLINE_MS` (5 s), or when the module exports no function `mount` (a named export, or a default export with one).
  - An address is loaded once per page; a failed one is loaded anew when asked again.
- **Hosting.** `pluginModules.view(source)` and `pluginModules.block(source)` give a `DeferredModule` per source, the same object each time, so a new revision of the views with the same code keeps a view or block mounted. `viewModule(entry)` (`builtinViews.ts`) gives a plugin's view its deferred module; `LayoutView` finds a plugin's block by `pluginBlockModule(type)` after the blocks built in. `ViewHosting` loads it first and mounts it once it came ([Mounting](#mounting)); a view that fails shows `view.failed`, a block's field stays empty with the administrator's mark ([Missing blocks](#missing-blocks)).
- **The published interface.** A plugin's module is mounted with `publishedView(view)` or `publishedBlock(block)`: a frozen object with the members of `ViewApi` (or `BlockApi`) and nothing else.
  - Each mount gets an object of its own, whose `subscribe` and `onAnnouncement` add their listeners through `Listeners`: `unmount` ends those still there, also when the module's own `unmount` throws or forgot them, each once, and a listener added after that is not kept. The frame's `ViewContext` lives as long as the page, so a view that forgot one would otherwise keep it, and its watch, for the evening.
  - Each field is read from the frame's `ViewContext` or the block's `BlockContext` at every access and each function is bound to it, so `t`, `commands`, `login`, `image` and `track` of the views and blocks built in never reach a plugin.
  - A list of the members is checked against the interface when compiled, so a field added to `ViewApi` must be listed.
  - `view.plugin` (and a block's `plugin`) is the plugin it is of, with its settings in effect; a block in a layout gets its own plugin, a block built in `null`.
- **Errors into the plugin's log.** What goes wrong (the load, a `mount` that throws or gives no handle with `unmount`, an `unmount` that throws) is written into the plugin's log with `POST /api/plugins/{package}/{part}/log` (`api.reportPluginError`):
  - **What is reported:** level `error`, the text `<module>: <load|mount|unmount> failed: <name>: <message>`, and the file, line and column of the first place of the error's stack in the plugin's files (`placeOf`, the file as its path in the package; else the module without a line).
  - **When:** only when an administrator is logged in on the page (`login` `admin`) and never in a preview, since the endpoint takes only an administrator's login; the same error once per page.
  - **Otherwise:** a report that cannot be sent is dropped. The error goes to the console as well, as for any view.
- **The type file.** `ViewApi`, `BlockApi`, the module contracts and the race data they name are published for plugins' authors as `ui/public/slotpilot-plugin.d.ts`, made from `viewApi.ts` and `blockApi.ts` by `pnpm gen:plugin-types` ([plugins.md](plugins.md#the-type-file)): a change to either needs the file made anew. The example plugins in `examples/plugins/` mount and unmount against the published interface in a test ([plugins.md](plugins.md#the-example-plugins)).
- `pluginModules.test.ts` holds a module loaded and mounted with the published interface (and a default export), the cache, a module without `mount`, one that does not load, the deadline, a `mount` that throws or gives no handle and an `unmount` that throws, each with its report, the listeners a mount left behind ended with it, and no report without an administrator or in a preview; `directory.test.ts` the entries of the views and blocks of plugins and the plugins left out.

## The version

There is one version for everything: the extension interface's `api`, `EXTENSION_API` in the store and `extensionApi` in the UI (the `api` of `schemas/slotpilot.design-values.json`, held equal by a Rust test). The view interface reports it as `view.api`, `VIEW_API` in `viewApi.ts` (a Vitest holds them equal); there is no file and no number of its own.

- **It rises only with a change that breaks packages.** An addition keeps it: a new field or function of `ViewApi` or `BlockApi`, a new helper of `format`, a new block, a new key of the format. Removing or renaming a member, or changing what one means, breaks views and raises it.
- **Additions are features.** Each addition to the interface gets a name in `VIEW_FEATURES` (`viewApi.ts`), and the service's `FEATURES` (`plugin_file.rs`) has the same list (a Vitest reads it). A view asks with `view.has(name)` (`hasFeature`) and makes do without; a plugin that cannot names it in its manifest's `features`, and a SlotPilot without it does not load the plugin (`feature_missing`). Version 1 has none yet: the interface as it is now is version 1.
- **Packages.** A layout or theme names the version in its manifest (`"api": 1`); a newer one is not loaded, an older one is brought up to date. A plugin loads only for the same version (`api_mismatch`): code cannot be brought up to date. The UI holds a plugin to both rules too ([Views and blocks of plugins](#views-and-blocks-of-plugins)).
- **Data of the race.** `Snapshot`, `Status` and the events come from the OpenAPI description. A field added there is an addition (a view reads what it knows and leaves the rest); a field removed or changed in its meaning breaks views as it breaks other programs of the API.

## One window, no isolation

The views and blocks of plugins run as ES modules in the page's own window, mounted the same way as the built-in ones. In the browser nothing isolates them. This is a known limitation, said plainly in the handbook's page on plugins: install plugins only from a trusted source.

- A view can do all that the person logged in may: it can call the API with their cookie (as an administrator: settings, users, backups, API tokens), send commands over the WebSocket, and read and change the page.
- That holds in the previews too: the previews of race views, themes and layouts (`PreviewFrame.svelte`) are frames of the same origin without `sandbox`, so a plugin's view or block shown there runs with the login of the administrator who edits a layout or theme.
- The permissions of packages only bind code in the service. A plugin's `role` (in this version only `read`) is no boundary for its code in the browser, and neither is the rule that an approval stays when no plugin asks for more rights. For code in the browser, the administrator's approving it is the decision to trust it; the approval dialog says so (`plugins.approve_trust`), and its line of rights is labelled as the rights in the service.
- That a view only shows is therefore a rule of the interface, not a security boundary: a plugin's module gets only the published interface (`publishedView`), but nothing keeps it from the page. The interface has no commands, and guard tests (`viewApi.test.ts`) hold `viewApi.ts` to that and to `import type` from the texts, forms, protocol, ghost and speed, with the version as its one value import; `blockApi.test.ts` holds the interface of blocks the same way.
- The service serves the JavaScript of a plugin that is on, by the checksum of its files ([plugins.md](plugins.md#serving-a-plugins-files)); the page loads it when it first shows one of its views or blocks ([Views and blocks of plugins](#views-and-blocks-of-plugins)).
- The pages carry a content security policy ([architecture.md](architecture.md#the-content-security-policy-of-the-pages)):
  - scripts, styles, fonts, images, sounds, frames and connections only from the service itself (`'self'`, and `data:`/`blob:` addresses the page makes);
  - a module of a view or block of a package must therefore come from the service (its package's files) and load what it needs from there: it cannot import code, fetch data or show images from other sites;
  - it shields nothing within the service, and it keeps other sites only out of what the page loads and connects to: a module can still navigate the page or open a window to another site and carry data in the address (only forms are held to the service, by `form-action`);
  - inline scripts and `eval` are refused; inline styles are allowed.
