# Race views

How SlotPilot knows its race views: the directory of the views, with an entry per view that says what the view is and what it can do; and the interface a view is given: what the frame hands it, the version it belongs to, and why it runs in the page's own window.

## Overview

A race view is a page a display shows, `/view/<id>?…` ([ui.md](ui.md#race-views) describes the views, their links and presets). The frame around a view, `ui/src/views/ViewPage.svelte`, keeps what every view shares: the connection, the lanes, sound and announcements, the slide show, the winner and heat screens, race control's commands, the replay bar and the warning of a lost connection. What differs from view to view is not asked by a view's name but read from its entry in the directory:

- `ui/src/lib/views/viewIds.ts`: the names of the views built in and their order, and their ids; no imports, so that the scripts under `ui/scripts/` read it too.
- `ui/src/lib/views/directory.ts`: the entries and the lookups, plain TypeScript (Lucide icons, `viewIds.ts`, what a layout can do from `lib/blockLayouts/`, and the revision of the entries as state), tested in `directory.test.ts`.
- `ui/src/lib/views/packages.svelte.ts`: the views of packages a page knows, loaded from the service and put into the directory ([Entries of packages](#entries-of-packages)).

The views built in come first; the layouts of packages that are on follow them once the page has loaded them.

## The directory

### The names and the ids

`viewIds.ts` holds `builtinViewNames`, the short names of the ten views built in (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `bracket`, `chaos`) in the order of the arrow keys and the menu, and `builtinViewId(name)`, the id of each: `slotpilot-<name>` (`slotpilot-tv`). The short name is the view's alias, its id before (see [Ids and aliases](#ids-and-aliases)). `shortName(id)` gives the short name back (an id without `slotpilot-`), as i18n keys (`view.design.<name>`) and picture files (`design-<name>-<mode>.png`) use it; they keep the short names, as they are no ids.

The module has no imports and only TypeScript that can be stripped (`erasableSyntaxOnly`): the screenshot scripts run under plain Node and import it as `../src/lib/views/viewIds.ts`. They read only this module, never `directory.ts`, which needs Svelte components for its icons. `pnpm check` (`tsc -p tsconfig.node.json`) checks it as the scripts load it.

### An entry

`ViewEntry` in `directory.ts`:

| Field | Meaning |
| --- | --- |
| `id` | the id links, presets and the menu use (`ViewId`) |
| `aliases` | older names still understood in links and presets, never written and never to be dropped (each view built in has its short name) |
| `kind` | `builtin`, or `layout` for the layout of a package (views of plugins are to follow) |
| `names` | its name (`title`, as in the menu), its tile in the chooser (`tile`) and the tile's note (`note`), each a `Label`: an i18n key (`{key}`) for those built in, its own text (`{text}`) for a layout's name; `labelText(label, t, language)` in `lib/i18n.ts` gives the text |
| `group` | its group in the chooser: `big`, `driver`, `analog` or `other`; `own` for the layouts of packages (`viewGroups()` has that group only while there are any) |
| `icon` | its Lucide icon, in the menu |
| `shape` | the screen it is made for: `wide`, `tall` (the timing tower) or `phone`; previews take their size from it |
| `lanes` | it shows lanes, and so has lanes, speeds, sound, the start lights and the winner screen to choose |
| `rotation` | the arrow keys and swipes step to it and from it |
| `ghost`, `rain`, `slideshow` | it may show the ghost, the rain falls over it, the slide show covers it while nothing is under way |
| `trackLogo` | its header shows the track's logo |
| `resultLook` | how the frame's result screens look over it: `standard` or `vintage` |
| `covered` | the frame's screens (bracket and evening results, slide show, no lanes, winner and heat) cover it; if not, it comes before them |
| `lostConnection` | when it sounds the warning of a lost connection: `none`, `always` (a device of its own) or `during_run` |
| `laneChoice` | its lanes come from the link (`link`) or are picked on the display (`pick`) |
| `controls` | where race control's commands show: the frame's `overlay`, beside the `phone`'s own buttons, in the bracket's `footer`, in place of the `chaos` button (without keys), or in a `block` of a layout that has the block `race-control` in every variant (no overlay, at any time); a layout with the phone or the chaos button in every variant is `phone` or `chaos` as those views are |
| `arming` | the display is armed first, before it acts on a press |
| `startLights` | where the start lights show while they count down: the frame's over the view (`frame`, every view built in), or a block of a layout that has the block `start-lights` in every variant (`block`), so the frame's stay away |
| `hint` | a line the chooser shows under the tiles while it is chosen, or `null` |
| `settings` | its own settings as a form description ([ui.md](ui.md#forms-from-a-description)); empty for those built in |
| `layout` | for a view built in that is made of blocks, its layout (`BuiltinLayout`, `builtinLayout(name)` in `ui/src/lib/blockLayouts/builtin.ts`): what the view is drawn as, and what a copy as a layout of one's own starts with; `null` for the others and for layouts of packages. The seven views of a grid have one: the TV big screen, the timing tower, the driver cockpit, the cockpit in columns, the sport dials, the chronograph and the vintage board; the phone, the chaos button and the bracket are components of their own and have none |
| `layoutPackage` | for a layout of a package, the layout as `GET /api/views` gives it (`PackageLayout`: its id, name, version, the layout as this UI read it, the addresses of its images), which the view is drawn from; `null` for the views built in |

The views built in, by their short names (their ids are `slotpilot-<name>`):

| View | Group | Shape | Lanes, rotation | Ghost | Rain | Slide show | Track logo | Result look | Covered | Lost connection | Lane choice | Controls |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| tv | big | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| tower | big | tall | yes | – | – | yes | yes | standard | yes | none | link | overlay |
| cockpit | driver | wide | yes | yes | yes | yes | – | standard | yes | none | link | overlay |
| columns | driver | wide | yes | yes | yes | yes | – | standard | yes | none | link | overlay |
| phone | driver | phone | yes | yes | – | – | – | standard | yes | during_run | pick | phone |
| sport | analog | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| chrono | analog | wide | yes | – | yes | yes | yes | standard | yes | none | link | overlay |
| vintage | analog | wide | yes | – | yes | yes | yes | vintage | yes | none | link | overlay |
| bracket | other | wide | – | – | – | – | yes | standard | – | none | link | footer |
| chaos | other | wide | – | – | – | – | – | standard | – | always | link | chaos, armed first |

`directory.test.ts` holds this table twice: against the entries, and against the functions that answer these questions, as they answered them before there was a directory.

Own settings may only have fields of the kinds `text`, `number`, `choice` and `color` (`viewSettingKinds`), under keys of `a-z 0-9 _` starting with a letter, at most 32 characters, each once (`settingsFit`).

### The lookups

- `viewEntries()`: every entry, in the order of the arrow keys and the menu.
- `viewEntry(id)`: the entry of a canonical id, `null` for anything else, an alias too.
- `resolveViewId(idOrAlias)`: the canonical id a link or preset means, by its id or an alias; `null` if none.
- `isViewId(value)`: whether `value` is the id of an entry.
- `rotationOf()`: the ids the arrow keys and swipes step through, in a circle.
- `replayEntries()`: the entries a saved run can be replayed in on a display alone (those with lanes).
- `defaultView()`: the first entry, the TV big screen: what a preset without a known view shows.
- `viewGroups()`: the chooser's groups in its order, each with its entries in the order of their tiles (`chaos` before `bracket` among the others). Each view built in is in exactly one group, checked when compiled and by a test.

They are synchronous, and the lists are made only when the entries change, so they cost nothing on a display. Each reads the revision of the entries (`entriesRevision` in `entriesRevision.svelte.ts`) as Svelte state, so what a page derives from a lookup (the entry shown, `hasGhost`, the menu …) is derived again when the views of packages change. A link with an id no view has opens the chooser, a preset with one shows the first entry; an id that may be a package's waits for the views of packages first ([Waiting for packages](#waiting-for-packages)).

The functions that asked by name before keep their names and read the directory: `showsLanes`, `showsTrackLogo` (`route.ts`), `hasGhost` (`ghost.ts`), `hasRainEffect` (`rain.ts`), `hasSlideshow` (`slideshow.ts`), `warnsOfLostConnection` and `alarmAudible` (`connectionAlarm.ts`), `showsRaceCommands` and `keyCommand` (`raceCommands.ts`), `stepDesign` (`switch.ts`) and `previewSize` (`lib/preview.ts`). Nothing else lists the views or has a type of the ids of those built in: a view is passed as a `ViewId`, a string, and the directory says whether it knows it.

### Who reads the directory

- **The chooser** (`ViewChooser.svelte`): the tiles in the groups and order of `viewGroups()` (so far the views built in), named by the entry's `names.tile` and `names.note` (`DesignTiles.svelte`, through `labelText`), each with the sketch of its id (`DesignPreview.svelte`, prop `view`); the view it starts with when its link names none, `defaultView()`; the line under the tiles, `hint`; the sections and switches by `lanes`, `slideshow`, `rain` and `ghost`; the name above the actions, `names.title`; the summary beside it (`viewSummary` in `lib/views/chooser.ts`) by `lanes` and `ghost`.
- **The side menu**: the views section is the chooser, then `viewEntries()` in their order, the layouts of packages after those built in (`menu.ts`, read on every call of `menuFor`, so the menu follows the directory); `SideMenu.svelte` shows each with its `icon` and `names.title`. Race control links each to `viewPath(id)` (`route.ts`), a race view to the same view with its own settings (`viewUrl`).
- **Replays and previews**: the results page offers a saved run's replay on one display in the views of `replayEntries()`, linked by `replayViewUrl(id, result)`; the themes tab and the theme editor preview the display in the same views. A preview's target names its view (`PreviewTarget` `{area: 'display', view, scene}`), which gives its address (`previewUrl`, from `viewPath`) and its size (`previewSize`, by `shape`).
- **Paths**: `viewPath(id)` is `/view/<id>`; `viewUrl`, `replayViewUrl`, `previewUrl` and the menu's links start with it, so no other place builds the path of a view.

### Ids and aliases

- **Ids.** A view built in has the id `slotpilot-<name>`; one built in later gets the same prefix and no alias. Links, presets, the menu, the chooser, its QR code, the replay links, the previews, the theme's display link, the guests' link to the phone view and the screenshot scripts write only the id.
- **Aliases.** Each view built in has one: its short name, which was its id before the ids had the prefix. Old links, printed QR codes, bookmarks and presets saved before name the views by it, so it is read wherever an id is: `/view/<alias>` (also with a slash at the end) by `parseRoute`, a preset's `design` by `viewFromPreset`, both through `resolveViewId`. An alias is never written, and **no alias may ever be dropped**: `directory.test.ts` holds each view to its short name as its alias. Reading is the migration: nothing on disk or in the database is rewritten, and a preset gets the id once it is saved again in the chooser. Anything else unknown, a percent-encoded path too (`/view/%74v`), opens the chooser in a link and the first view in a preset, as before.
- **The address bar.** A view opened by an alias puts the address by its id into the address bar at once (`history.replaceState`), so bookmarks and copies of the address carry the id: `canonicalViewAddress(pathname, search)` in `route.ts` gives `/view/<id>` (without a slash at the end) with the query as it is, letter by letter, unknown parameters and a replay's position included, and `null` for every other address; `openedLink` in `lib/views/preview.ts` leaves a preview's address as it is, and a preset's address (`/preset/<slug>`) stays too. There is no redirect in the service, which does not know the views' names. The view writes its address anew on every change anyway (`viewLink`).
- **The display's name.** A display names itself to the service by the id of its view and its lanes (`slotpilot-tv 1,3`, `displayName` in `lib/probe.ts`), in the service's log and the latency table of the track test page. The service keeps names up to 128 characters (`MAX_DISPLAY_NAME`); `probe.test.ts` checks that the longest name of a view built in, with 15 of 16 lanes, fits.
- **Older versions.** SlotPilot 0.1.0 knows no ids with the prefix: a new link opens its chooser, and a preset saved since opens there as the TV big screen, as its fallback for an unknown view (the handbook's updates page says so).

### Ids and packages

Every id and every alias is reserved for packages: no package in the data folder may take one (`RESERVED_IDS` and `BUILTIN_PREFIX` in `crates/slotpilot-store/src/extensions.rs`, mirrored in `ui/src/lib/appearance/validate.ts`). The ids share their prefix with the themes built in (`builtin/extensions/slotpilot-*`); a test holds that no theme built in has the id of a view. The tests hold the directory to the mirror (each id starts with `BUILTIN_PREFIX` and passes `isValidId` and `isReservedId`; each alias is in `RESERVED_IDS`, none is an id, none comes twice), and `validate.test.ts` holds the mirror to the service by reading `extensions.rs` as text. The five names of the certificate designs built in are reserved only for certificate designs (`is_reserved_for`), not in the mirror.

### Entries of packages

A layout of a package that is on is a race view like those built in: it has an entry in the directory, so links, presets, the slide show's covering, the arrow keys, replays and previews take it as they take a view built in.

- **Loading.** `ViewPackagesState` in `ui/src/lib/views/packages.svelte.ts` (one per page, `viewPackages`) loads `GET /api/views` (`api.viewPackages()`): the layouts that are on and usable, with the revision of the views. `main.ts` starts the load before any page mounts, beside the look, and waits for it at most `PACKAGES_DEADLINE_MS` (2 s); an answer after that is applied when it comes. App.svelte and ViewPage.svelte pass each status's `views_revision` to `follow`, which loads again when it differs from the revision loaded, also when it is smaller (the service started again); once per revision while that load is on its way, again after one that failed, and a load answered after a later one is dropped. `loaded` says whether a load has come.
- **Registering.** `registerPackageEntries({layouts})` in `directory.ts` puts the layouts into the directory in place of those put there before, after the views built in, in the order given (the service sorts them by id), and counts up the revision of the entries. A layout's entry: its id (no aliases), `kind: 'layout'`, its name as `{text}` for its title and tile, the note `view_packages.layout_note`, group `own`, the icon `layout-dashboard`, what its blocks let it do (`layoutCapabilities`: as the TV big screen, with race control's commands where its blocks of commands say, `ghost` for the ghost's block or the phone and `startLights: 'block'` for the block of the start lights in every variant; [The blocks of commands](#the-blocks-of-commands)), no own settings, `layout: null` and `layoutPackage`. A layout with a reserved id, one whose id came before, and one this UI cannot read (`readLayout`) are left out. `defaultView()` stays the TV big screen.
- **Drawing.** `viewModule(entry)` in `ui/src/views/builtinViews.ts` gives the module of an entry: a view built in by its id, a layout drawn by `LayoutView` as a grid from `layoutPackage.layout`, with the addresses of its package's files (`layoutPackage.files`), where the blocks `image` and `logo` find the images the layout gives them. The module is the same for the same entry, so the view stays mounted; a new revision gives new entries and so mounts a layout shown anew, with its change. A layout switched off or deleted is no longer in the directory: a display showing it shows the TV big screen, its address keeping the id, and the layout again once it is back on.
- **Chooser and menu.** The chooser offers the layouts as tiles in the group `own`, after the groups of the views built in, in the order of `viewEntries()`; the tile shows a sketch of the layout's wide variant (`LayoutSketch.svelte`, [ui.md](ui.md#view-chooser)). The side menu lists them after the views built in. Both follow a new revision: `viewGroups()` is part of the lists made anew with the entries, and `menuFor` reads `viewEntries()` on each call, so the menu, drawn from it in the template, is drawn again.

### Waiting for packages

A link or preset may name a layout before the page has the views of packages. So that a display started before the service, or a slow answer, never loses it, `route.ts` keeps such a view pending instead of falling back at once:

- **Pending.** An id the directory does not know but a package may have (`isPackageViewId`: an id of a package, `isValidId`, not reserved) gives settings with `pending: true` (`ViewSettings.pending`), the id in `design` and the view's own settings (`options`) as they came: `parseRoute` for `/view/<id>`, `viewFromPreset` for a preset's `design`. Any other unknown id opens the chooser (link) or the first view (preset) at once, as before.
- **Written as they came.** While pending, `viewUrl` writes the id and every own setting as it came (`rawOptionsQuery`), and `presetSettings` stores them likewise, so a display's address, and a preset saved again in the chooser meanwhile, keep them.
- **Deciding.** Once `viewPackages.loaded`, `resolvePending(settings, unknown)` gives the settings of the view if it is known now (`pending: false`, own settings kept); else for a preset (`'first'`) the first view, for a link (`'chooser'`) `null`. `resolveRoute(route)` does this for a link: the view, or the chooser with the rest of the link. A layout that is off is not in `GET /api/views`, so it counts as not known.
- **Where.** `main.ts` decides a link at once if the views came in time; else `ViewPage` waits, showing the message of a lost connection (`shownScreen` gets no snapshot while pending, the start lights do not show, and the arrow keys and swipes stay where they are), and decides when they come: the view, the first view for a preset, or for a link `onunknown`, which goes on to the chooser with the link's settings (`/view?…`). `openPreset` (`lib/views/preset.ts`) decides a preset at once when the views are there; `PresetView` hands it on pending otherwise. In the chooser, a preset loaded with a view pending says so (`view_packages.waiting`) and is decided when the views come; choosing another view ends it.
- **Older versions** of SlotPilot know no layouts: a link to one opens their chooser, a preset with one their first view.

### Adding a built-in view

A new view built in is one more name and one more entry; nothing else asks for it by name. The compiler and the tests point at each place that is left out:

1. **The name**: its short name in `builtinViewNames` (`viewIds.ts`), at its place in the order of the arrow keys and the menu. Its id is `slotpilot-<name>`, which the prefix already reserves for packages.
2. **The entry** (`directory.ts`): its group and tile in `groupTiles`, its capabilities and Lucide icon in `builtins`, and the row of the table in `directory.test.ts`. It gets **no alias**: an alias is a view's id from before the prefix, and only the ten first views had one, so the alias each entry gets from its short name (`aliases: [name]`) is for those ten alone; the test that holds every alias in `RESERVED_IDS` fails until the new view has none.
3. **The texts**: `view.design.<name>`, `view.design_tile.<name>` and `view.design_note.<name>` in `ui/src/lib/i18n/en.ts` and `de.ts`, and its `hint` there if it has one.
4. **The sketch** of its tile in `DesignPreview.svelte`.
5. **The adapter**: its module in `builtinModules` (`ui/src/views/builtinViews.ts`), from its design component and the props it reads (`svelteView`, `getters`), with a test in `builtinViews.test.ts`; or, for a view made of blocks, its layout in `builtinLayout` (`ui/src/lib/blockLayouts/builtin.ts`), drawn by `LayoutView` ([The TV big screen made of blocks](#the-tv-big-screen-made-of-blocks)).
6. **The pictures**: its place in the handbook's gallery, `galleryViews` in `ui/scripts/screenshots.ts` (a test holds the gallery to every name), then `pnpm screenshots design-<name>`; and its size and lanes in `ui/scripts/viewshots-lib.ts` if they differ from the TV big screen's, so that `pnpm viewshots` takes it as its own. A comparison then reports its pictures as `NEW`.
7. **The handbook**: its row in "The designs" and its pair in the gallery of `docs/user/src/race-control/race-views.md`, and wherever it acts unlike the others.

## What the frame keeps

`ViewPage.svelte` keeps what every view shares and asks the view's entry, never its id, how it treats it:

- the connection, the login and the menu; sound, announcements and the tones of the start lights; the start lights over the view, the rain and the slide show; the winner, heat, evening and bracket screens; the phone's lane choice, race control's commands and the replay's notice and bar; the warning of a lost connection and the arming of the chaos button;
- the page's title (`names.title`), whether the page scrolls (only for the `phone` shape, which also leaves room below the view for race control's buttons over it), and how its result screens look over a view (`resultLook`);
- the lanes shown and their choice on the display (`laneChoiceOf` in `host.ts`): a view whose entry picks its lanes (`laneChoice: 'pick'`, the phone) shows those of the link, else those chosen on this display before, and asks with neither; the driver may choose others (`lanes.canChoose`) only when the link gave none and never in a preview, which shows all lanes. Every other view shows the lanes of its link;
- the arming of a view armed first (`arming`, the chaos button: the frame's tap screen, and no arming by the first touch elsewhere), and the warning of a lost connection, which says for a view with lanes that its times stand still;
- its log (`heardLog` in `ui/src/lib/views/host.ts`, at most `LOG_LENGTH` entries), which it hands a view as it is.

Which screen fills the frame is `shownScreen` in `ui/src/lib/views/host.ts`, a pure function of whether there is a snapshot, whether the lanes are being chosen, the entry (`covered`, `controls`), the result screen, the slide and the idle display, the number of lanes shown and whether race control's commands show. In this order:

1. no snapshot: the message that the connection is lost (or that the replayed result is unknown);
2. the phone's lane choice;
3. a view the frame's screens never cover (`covered: false`, the chaos button and the bracket): the view;
4. for every other view the frame's screens: the bracket as a result, the evening's plan, the slide show, the message that no lane is shown, the winner or a heat's finish;
5. the view.

Race control's commands lie over the view and over the message about the lanes (`overlay`) for views whose `controls` are `overlay` or `phone`; the result screens and the slide show have them in their footer, the bracket in its own, the chaos button in place of its button and a layout with a block of commands (`block`) in that block, never over it. While a view is pending ([Waiting for packages](#waiting-for-packages)) the frame shows the message of a lost connection. `host.test.ts` holds `shownScreen` and `laneChoiceOf` to the frame's choice by the views' names from before the directory, for every view in every state.

A guard test in `directory.test.ts` reads every source of the UI (`ui/src/**/*.ts` and `*.svelte`, its tests apart) and fails on a comparison of a view's id (`design`, `view`, `id`, also as a property such as `settings.design` or `entry.id`) with the name or id of a view built in, either way round, and on a fixed address `/view/<name>`. Comparisons of other things with such a word, as of a result screen (`result === 'bracket'`), an event (`kind === 'chaos'`) or a race's format (`meeting.format === 'bracket'`), are no such comparison, and lines of comments may show an address as an example. Only four sources may name the views built in, each listed in the test with its reason: `viewIds.ts` and `directory.ts`, which give them their names and entries, `builtinViews.ts`, which mounts each through its adapter, and `DesignPreview.svelte`, which draws each one's sketch.

## The view interface

A race view is shown by the frame around it (`ui/src/views/ViewPage.svelte`), which keeps the connection, the login, the sound, the menu and its own screens. What the frame gives a view is one object, `ViewApi`, in `ui/src/lib/views/viewApi.ts`. That file holds only types, the type `ViewId` and the version `VIEW_API`: no Svelte, no texts of SlotPilot, no commands. It is cut so that it can later be published unchanged as the library for views of packages.

A view is a module with `mount(target, view)`, which shows it in `target` (an element the frame owns) and returns a handle with `unmount()`:

- The frame mounts a view only once it has a snapshot, and unmounts it when one of its own screens covers it or another view is chosen. It may mount it again at any time.
- `unmount` takes away all the view added to its target and ends what it started: timers, and the listeners it gave `subscribe` and `onAnnouncement`, by the functions these returned.
- Should `mount` or `unmount` throw, the frame catches it, writes it to the console and shows in the view's place that the view cannot be shown. The frame goes on (sound, menu, its own screens), and a failed unmount does not keep the next mount from being tried.

What `ViewApi` holds, each field read from the frame at the moment it is read:

- `api` (the version), `id` (always the canonical id, also when the link named an older one);
- `snapshot` (never `null` while mounted), `status`, `source` (`live`, `replay` or `sample`), `preview` (a preview in a frame acts on nothing) and `connected`;
- `area`: the width and height the view has, in CSS pixels. Today it is the window's inner size; the element the frame mounts into is `display: contents`, so a view still measures itself against `100vw` and `100vh`.
- `lanes`: the lanes shown (counted from 0), whether the frame lets the driver choose others (`canChoose`), and `choose()`, which opens the frame's lane choice;
- `log`: the race events of the shown lanes and of the race that have a text, newest first, at most 12. It is the single source of truth of what a log shows: it empties when a race starts anew, a replay begins or ends, or a replay jumps, and `subscribe` reports that like any other change. There is no reset of its own. An entry keeps `at_ms` (the race clock) as the API writes it, so that the frame hands on its log without mapping it on every change;
- `onAnnouncement(listener)`: every race event of the shown lanes and of the race as it comes, with its text or `null`. The frame gets them from `heardEvents` (`ui/src/lib/views/announce.ts`), whose `heard` holds every event of the lanes beside `entries`, which hold only those with a text. `log` and `onAnnouncement` are only for views that show lanes; for others the log stays empty and nothing is announced;
- `look`: the colour scheme, the language, a `revision` that changes with the scheme, the theme and a preview's theme, `value(name)` for a public design value as computed now (`null` for an internal or unknown one), the theme's logo and the track's logo;
- `speed`, `ghost` (only for views with a ghost) and `options`, the view's own settings by the description of its entry, each valid value given or else its default (`viewOptions`, see [Own settings in links and presets](#own-settings-in-links-and-presets));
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

A view's own settings are those its entry describes (`settings`, a form description). Those built in have none, so nothing of this shows for them today; a Vitest gives a test entry settings of every kind and takes them through links, presets and back (`options.test.ts`). The code is in `ui/src/lib/views/options.ts`:

- `ViewSettings.options` holds them as texts by key, unchecked, as the link or preset gave them. They are kept whatever view is shown, so the arrow keys and swipes step on with them, and come back with the view that describes them.
- A link carries them last, as `o.<key>=<value>` (`linkOptions` reads them, `optionsQuery` writes them, the value encoded). A key of another form is dropped on reading; of a key given twice the first counts.
- A preset holds them in the field `options`, an object of texts (`presetOptions` reads it, taking numbers as texts too). A preset without it, as all saved before, has none.
- While the view is pending ([Waiting for packages](#waiting-for-packages)), all are written as they came. Otherwise written, to a link and to a preset alike, are only the keys the view shown describes, of the kinds a view may have, whose value is valid and not the default (`writtenOptions`). So a view without own settings gets the link and the preset it had before, character for character, and a preset has `options` only when there is something in it. An older SlotPilot ignores the field and the parameters.
- The view gets the values by its description (`viewOptions`): a number as a number, a switch as `on` or `off`, an invalid or missing value as the default, fonts, images and secrets never from a link. Own settings are texts, numbers, choices, colours and switches (`viewSettingKinds`); a switch is written only where it is not its default, so `o.<key>=off` for one that is on unless told otherwise.
- The chooser shows a section for them only for a view that has a field (`hasOwnSettings`), with `DescribedForm.svelte`, numbered after the display options. Its form is made anew for each view chosen and each preset loaded; what it held goes into the options (`formOptions`), an empty, invalid or default value dropping its key.

### Open for plugins

Left open until views of packages come, as no built-in view needs it and it would stay untested:

- the state of a replay (paused, its speed) for views with a clock of their own;
- helpers for the names of lanes and for times per language (`laneLabel` needs `t`, which only built-in views have);
- the names of an entry as a `Text` in place of a message key;
- how additions to `Snapshot` and `Status`, which come from the OpenAPI description, count for the version.

## Blocks

A block is a small view in one field of a layout: a clock, the standings, the lane cards, an image. A layout places blocks on a grid; each block is a module like a view and gets the view's interface with what belongs to its field. What is there so far is the contract, the context per block, the directory, the format of a layout in the UI ([below](#the-layout-format-in-the-ui)), the drawing of a layout ([Drawing a layout](#drawing-a-layout)) and the blocks built in ([The blocks of the race](#the-blocks-of-the-race), [The blocks of times and of the kinds of race](#the-blocks-of-times-and-of-the-kinds-of-race), [The blocks of design](#the-blocks-of-design)); the TV big screen is the first view made of blocks.

### The block interface

`ui/src/lib/views/blockApi.ts` holds the contract, like `viewApi.ts` only types, so that it can later be published unchanged for blocks of plugins:

- `BlockModule` has `mount(target, block)`, which returns a `ViewHandle`, as a view's module does. `target` is the element of the block's field, which the frame owns; it may unmount and mount the block again at any time (another layout, another variant of it, a screen covering it). What `mount` and `unmount` throw is caught; the field then stays empty.
- `BlockApi` extends `ViewApi`. Four fields are the block's own:
  - `area`: the area of its field in CSS pixels, not the window's;
  - `unit`: the CSS pixels of one design pixel. A layout is drawn for a size of reference and scaled to the screen, as the TV big screen is today with `--v`; the field's element has the unit as the custom property `--v` too;
  - `options`: its own settings in the layout, by the description of its entry, each valid value given or else its default;
  - `pluginData`: what the service part of the block's own plugin published last, `null` for none and always for a block built in.
- Everything else (`snapshot`, `status`, `log`, `lanes`, `look`, `speed`, `ghost`, `onAnnouncement`, …) is the view's, so every block of a layout sees the same race.
- A guard test (`blockApi.test.ts`) holds the file to `import type` from `viewApi.ts` and the forms only, to types without any value, and to no commands and no login.

### The context of a block

`BlockContext` in `ui/src/lib/views/blockContext.svelte.ts` is the frame's side, one per block of a layout. It is made from the view's interface as a built-in view gets it (`BuiltinViewApi`, the frame's `ViewContext`) and the block's sources (`BlockSources`: `area`, `unit`, `settings` (the entry's description), `options` (as the layout gives them, unchecked), `pluginData`, and for a block built in `image`, `commands` (what its entry gives, `none` unless given) and `controls` (where the view has race control's buttons, `overlay` unless given), functions read at every access):

- It overrides `area`, `unit`, `options`, `pluginData` and `commands` and hands on all else of the view without a copy: the snapshot of each tick is the view's object, and `lanes` and `look` are the very objects of the `ViewContext`. Its `commands` are those of the view that its entry gives (`blockCommands`), so a block that gives none gets none, whatever the login. `onAnnouncement` is the view's, so a block hears the race events the frame hands the view.
- `options` come from `blockOptions` (`options.ts`): a layout holds a text, a number or yes or no per key; a value of the field's kind that is valid counts, anything else gives the default, and keys the description does not name are ignored. So a layout that names a setting a block does not know, or one of the wrong kind, still shows the block.
- `subscribe` watches the view's sources (`track()` of `BuiltinViewApi`, which only views built in get, no part of the interface) and the block's own in one watch, made with the first listener and ended with the last (`Subscribers`, which the `ViewContext` uses too). The watch is a parameter, as for the view.
- A block built in gets `BuiltinBlockApi` (in `viewContext.svelte.ts`): the interface with `t`, `commands` and `login`, the same as a built-in view gets (`BuiltinViewApi`), and `image`, where the image the layout gives the block is served (the source `image` of `BlockSources`, `null` without one). Only the blocks `image` and `logo` may name an image, an image of the layout's own package; a plugin's block has its own files and gets no `image`. `login` is what the display is logged in as (`race_control`, `admin` or `null`, always `null` in a preview), read from the frame's `CommandSources.role`; it lets a layout show a missing block to administrators only.

### The directory of the blocks

`ui/src/lib/views/blockEntries.ts` has an entry per type of block (`BlockEntry`), and everything that asks about a block asks there by its type (`blockEntries()`, `blockEntry(type)`; `null` for a type there is no block of, which a layout shows as an empty field rather than as an error):

- `type`, `kind` (`builtin` or `plugin`) and, for a plugin's block, `plugin`, the id of its package;
- `names`: `title` and `note` as a `Label` (`lib/i18n.ts`), either a text of SlotPilot by its key (`{key}`) or a text of a package (`{text}`, one for every language or one per language);
- `group` in the editor's palette (`race`, `times`, `extras`, `design`, `commands`, `plugin`), `icon`;
- `settings`, of the kinds a view's own settings may have, `switch` among them;
- `size`: the smallest field it fits in and the one it gets when placed, in cells of the grid (columns, rows);
- `lanes` (it shows lanes and follows those of the display) and `commands` (`none`, `chaos` or `race_control`).

The types have two forms that never meet, since only a plugin's has a dot:

| Block | Form | Examples |
| --- | --- | --- |
| built in | `a-z 0-9 -`, starting with a letter, at most 40 (`isBuiltinBlockType`) | `clock`, `lane-cards` |
| of a plugin | `<package-id>.<name>`: the package's id as a package's id is (`isValidId`, so it may start with a digit), a dot, and a name of `a-z 0-9 -` that may start with a digit, at most 40 (`pluginBlockType`) | `club.wind`, `3d-board.wind` |

`isBlockType` holds for both forms; whether there is such a block is `blockEntry`'s question. The blocks built in so far are the three parts of the TV big screen, `header`, `lane-cards` and `footer` ([below](#the-tv-big-screen-made-of-blocks)), the two of the timing tower, `tower-list` and `tower-side` ([below](#the-timing-tower-made-of-blocks)), the one of the driver cockpit, `cockpit-cards` ([below](#the-driver-cockpit-made-of-blocks)), the two of the cockpit in columns, `cockpit-columns` and `track-power` ([below](#the-cockpit-in-columns-made-of-blocks)), the two of the sport dials, `sport-header` and `sport-dials` ([below](#the-sport-dials-made-of-blocks)), the two of the chronograph, `chrono-header` and `chrono-watches` ([below](#the-chronograph-made-of-blocks)), the two of the vintage board, `vintage-board` and `vintage-clock` ([below](#the-vintage-board-made-of-blocks)), the blocks of the race, `clock`, `laps`, `standings`, `start-lights`, `status` and `logo` ([The blocks of the race](#the-blocks-of-the-race)), and those of times and analysis and of the kinds of race, `last-laps`, `best-laps`, `lap-chart`, `sectors`, `ghost`, `best-notice`, `fuel`, `tires`, `heat-plan`, `bracket`, `evening` and `series` ([below](#the-blocks-of-times-and-of-the-kinds-of-race)), and those of design besides `logo`, `text`, `image`, `time-of-day`, `signup-qr` and `ticker` ([below](#the-blocks-of-design)), and those of commands, `chaos-button`, `race-control` and `phone` ([below](#the-blocks-of-commands)). Their modules are in `ui/src/views/builtinBlocks.ts` ([Drawing a layout](#drawing-a-layout)); a test holds the two lists to the same types, and another the starter layout to blocks there are.

The service checks the same forms in a layout package (`layout_file::is_block_type`, [extensions.md](extensions.md#layouts)); a test there reads `BUILTIN_BLOCK_TYPE` and `PLUGIN_BLOCK_NAME` from this file, so the two stay in step.

## The layout format in the UI

A layout is a package of the kind `layout` ([extensions.md](extensions.md#layouts) has the format and the service's rules). The UI's side of it is in `ui/src/lib/blockLayouts/` (not `lib/views/layout.ts`, which sizes the grids of lane cards):

- `format.ts`: the types of a layout as the service reads and writes it, every value of a grid given (`LayoutFile`, `Variant`, `PlacedBlock`, `SettingValue`), the limits (`MAX_GRID`, `MAX_BLOCKS`, `MAX_SPACING`, `MAX_SETTINGS`, `MAX_SETTING_TEXT_CHARS`, `IMAGE_BLOCKS`), the variants in their order (`variantNames`) with the size each is made for (`referenceSizes`: 1600 × 900, 900 × 1600, 390 × 844), `presentVariants(layout)`, and `starterLayout()`, a fresh copy of the starter layout, imported from `schemas/examples/extension.v1.layout-starter.json`, the file the service reads too. A test reads the limits and sizes from `layout_file.rs`, so the two stay in step.
- `validate.ts`: the service's rules, mirrored so that an editor has its answer at once. `layoutProblems(layout, at = 'layout')` names every problem, each with the reason and field the service gives (`layout.variants.wide.blocks[3].x`), in the order the service checks, so the first is the one the service would answer; settings in the byte order of their keys, as the service checks them; nothing more of a block whose type is of no form. Where a grid's size is no valid one, its blocks are checked against the largest grid only. `readLayout(value)` is a copy as the service writes it back (every value of a grid given, empty `settings` left out), or `null` if a rule is broken. What a block understands is no rule: `blockOptions` takes care of its settings, and a type there is no block of leaves its cells empty. The tests hold every example (`extension.v1.layout*.json` and `invalid-layout-*`, also as whole manifests through `manifestProblems`) and the same table of rules as the service's `each_rule_is_told_with_its_reason_and_field`; whether an image is in the package only the service can tell.
- `render.ts`: drawing a layout as a grid.
  - `variantFor(area, layout)` gives the variant a screen shows and its name: `wide` when the screen is at least as wide as high, otherwise `phone` under 600 pixels wide (`PHONE_WIDTH`) and `tall` above; a variant the layout lacks falls back to `tall`, then `wide`.
  - `gridStyle(name, variant)` is the CSS of the grid's element: `--v` as `min(100vw / W, 100vh / H)` for the variant's size of reference (a layout always fills a whole page, as the TV big screen does), the columns and rows (`auto` for those of `fit_columns` and `fit_rows`, `minmax(0, 1fr)` for the others), and padding and gap in design pixels.
  - `cellStyle(block)` places a block on its cells (`grid-column`, `grid-row`); blocks are drawn in their order, so a later one lies over an earlier one.
  - `layoutCapabilities(layout)` is what a layout can do as a race view, the capabilities of a view's entry: those of the TV big screen, except where race control's commands show, the lanes and the warning of a lost connection when every variant has a block of commands ([The blocks of commands](#the-blocks-of-commands)), `ghost` when a variant has the block `ghost`, `cockpit-cards`, `cockpit-columns` or `phone`, and `startLights: 'block'` when every variant has the block `start-lights` (the frame then shows no start lights over the layout; a variant without the block would otherwise show none). A type there is no block of counts as none.
- `builtin.ts`: `BuiltinLayout {layout, arrangement, root?}`, the layout of a race view built in with an internal mark of how it is drawn: `grid` like any layout, or `stack`, its blocks as the children of the view's old root (`root`) with its old styles, so that the page keeps its elements and styles and the view its look to the pixel. The mark never goes into a package: a package's layout is always drawn as a grid, and one that names `arrangement` or `root` is refused (`unknown_value`). `layoutToCopy(builtin)` is the layout alone, as a copy of its own, for a copy as a layout of one's own, which draws as a grid. `builtinLayout(name)` gives the layout of a view built in by its short name, `null` for one not made of blocks; the directory has it as the entry's `layout`.

## Mounting

`ViewPage.svelte` shows a view mounted through its interface in `ui/src/views/ViewHost.svelte`, in the place of the view in the frame's screens:

- `ViewHost` is an element of the frame with `display: contents`, so the view lays itself out against `100vw` and `100vh` as a child of the page, pixel for pixel as before. It lives as long as the view shows: a screen of the frame that covers the view takes it away, and with it the view.
- It hands the module and the interface to `ViewHosting` (`host.ts`), which mounts the view in the element. Another module or interface (the arrow keys stepped to another view) unmounts the view shown first and then mounts the next; the same again mounts nothing, so a view is never mounted twice.
- Should `mount` throw, the error goes to the console, what the view left in the element goes too, and `ViewHost` shows the message `view.failed` ("This view cannot be shown.") in the view's place; the view is not tried again until another view is chosen or the place was left. Should `unmount` throw, the error goes to the console, the element is emptied, and the next view is mounted all the same. The frame goes on either way: sound, menu and its own screens.
- The frame has one `ViewContext` for its life. Its sources are the frame's own state: the snapshot shown (a replay's moment or the race), the status, `viewSource` (`live`, `replay`, or `sample` for the replay of result 0), the lanes shown, the lane choice (`laneChoiceOf`), the log, the colour scheme and language, the rain's key of the look as `revision`, the display's logo and the track's, the speed, the ghost, the entry's description of its own settings and the options of the link or preset, and the window's inner size, followed by the window's `resize` (`bind:innerWidth`, `bind:innerHeight`); for the commands of the views built in, its login, race control's buttons, the last refusal, its warning of a lost connection and its connection (`CommandSources`). What `heardEvents` heard goes to the log (`heardLog`) and to the view's listeners (`announce`).

The views built in are modules made by `ui/src/views/builtinViews.ts`, with the two helpers of `ui/src/views/mounting.ts`, which the blocks built in use too:

- `svelteView(Component, props)` makes a design component a module: `mount` calls Svelte's `mount` with `props(view)` and `unmount` Svelte's `unmount`. The design components are unchanged.
- The props are getters (`getters`) over the interface: each reads the interface when the component reads the prop, and the interface reads the frame's state, so the component follows the snapshot, the lanes, the log and the language as it did as the frame's child, without a copy. `t` is the frame's function, which reads the language at each call.
- `builtinView(id)` gives the module of a view: the TV big screen (`LayoutView` with its layout from the directory and the interface it is given, which hands it to its blocks; see [The TV big screen made of blocks](#the-tv-big-screen-made-of-blocks)), the tower, the cockpit, the columns, the sport dials, the chronograph and the vintage board (likewise; see [The timing tower made of blocks](#the-timing-tower-made-of-blocks), [The driver cockpit made of blocks](#the-driver-cockpit-made-of-blocks), [The cockpit in columns made of blocks](#the-cockpit-in-columns-made-of-blocks), [The sport dials made of blocks](#the-sport-dials-made-of-blocks), [The chronograph made of blocks](#the-chronograph-made-of-blocks) and [The vintage board made of blocks](#the-vintage-board-made-of-blocks)), the phone (snapshot, lanes, speed, ghost, `t`, with its buttons from `commands`, chaos and pause or resume, and the lane choice when `lanes.canChoose`), the chaos button (snapshot, `t`, whether a replay shows, chaos, race control's buttons, the run to recover and the lost connection) and the bracket (`BracketScreen` in its own look, the track logo and race control's buttons at its bottom). The map of the modules is checked to have every view built in when compiled (`satisfies Record<BuiltinViewName, …>`).
- `builtinViews.test.ts` mounts them with a fake Svelte `mount`: each gets the props it read as the frame's child (the seven views of a grid their layout and the interface), the props follow the interface (read from the phone and the bracket), the commands of the phone and the chaos button go out as `commands` allows, and the race events the frame hears reach the log of the TV's foot and of the tower's column (each mounted over the interface its view was given, as its layout mounts it) (no picture of the race views shows a log; see "Comparing the race views" in [building.md](building.md)).

## Drawing a layout

`ui/src/views/LayoutView.svelte` draws a layout as a race view: it is given the layout (`DrawnLayout`: a package's `LayoutFile` or a view's `BuiltinLayout`), the view's interface as a built-in view gets it, and the modules of the blocks by type (the blocks built in by default, `builtinBlock`). What it draws comes from `layoutDrawing(layout, view.area)` in `ui/src/lib/blockLayouts/hosting.ts`, which is pure and tested without a DOM:

- the variant for the screen (`variantFor`), and the CSS pixels of a design pixel (`unit`): the screen against the variant's size of reference, the same value as `--v`;
- the arrangement: a layout of a package is **always a grid**, whatever else it names; only a layout built in marked `stack` is drawn as a stack;
- a cell per block, in the variant's order (a later one lies over an earlier one), each with a key of its own (arrangement, variant, place in the list and type). The keys stay while the screen only changes its size; a turned screen shows another variant and so other keys, and every block of the old variant is unmounted and those of the new one mounted.

A **grid** is an element filling the page (`100vw` × `100vh`, `border-box`, the view's font and page background) with `gridStyle` (with `--v`, the tracks, padding and gap). Each block's field is a cell (`cellStyle`) with `min-width: 0; min-height: 0; overflow: hidden; position: relative`, so a block never makes its cell larger than the grid gives, except in a row or column of `fit_rows` or `fit_columns`, which takes its content's size. Inside the cell, the block's element is a flex column filling it, with `--v` in pixels (`unit`); so a part made as a child of a view's column, like the lane cards with `flex: 1`, fills its field as it did there. The block's `area` is the cell's size, measured with a `ResizeObserver`.

A **stack** is the view's old root, an element of the class `root` names, whose styles are global ones of that class (in `ui/src/views/layoutRoots.css`, which `LayoutView` loads; `designValues.test.ts` holds each such root to the page background, as it holds the roots of the other views, and to a class no other component of the UI has, as a global rule would style that element too), and the blocks' elements are its children with `display: contents`. The page then has the same elements and styles as the view had as one component, and the view looks the same to the pixel. A block of a stack has no field of its own: its `area` is the view's, and it inherits `--v` from the root, which sets it for the variant's size of reference.

Each field is a `ui/src/views/BlockHost.svelte`, which makes the block's `BlockContext` (its area, the unit, its entry's description of settings, its settings in the layout, the commands its entry gives and where the view's entry has race control's buttons, which `LayoutView` reads from the directory by the view's id) and mounts the module through `BlockHosting` (`hosting.ts`), as `ViewHost` mounts a view through `ViewHosting`: another block in the same field unmounts the one before, leaving the field unmounts it, and what `mount` or `unmount` throws goes to the console (“A block failed to mount”) and empties the field. A block that failed is not tried again until another is to be shown; the other blocks and the frame go on.

The blocks built in are modules made by `ui/src/views/builtinBlocks.ts` with `svelteView` and `getters` (`mounting.ts`), as the views built in are, over the block's interface: `header` (`TvHeader`: snapshot, track logo, `t`, and its settings), `lane-cards` (`LaneCards`: snapshot, lanes, speed, `t`, and the parts of a card its settings show) and `footer` (`TvFooter`: snapshot, log, `t`, and its settings), the props each had as a child of the TV big screen besides its settings, `tower-list` (`TowerList`: snapshot, lanes, speed, track logo, area, `t`) and `tower-side` (`TowerSide`: snapshot, log, `t`), `cockpit-cards` (`CockpitCards`: snapshot, lanes, speed, ghost, `t`), `cockpit-columns` (`CockpitColumns`: snapshot, lanes, speed, ghost, `t`) and `track-power` (`TrackPower`: snapshot, `t`), `sport-header` (`SportHeader`: snapshot, track logo, `t`) and `sport-dials` (`SportDials`: snapshot, lanes, speed, `t`), `chrono-header` (`ChronoHeader`: snapshot, track logo, `t`) and `chrono-watches` (`ChronoWatches`: snapshot, lanes, speed, `t`), `vintage-board` (`VintageBoard`: snapshot, lanes, speed, track logo, `t`) and `vintage-clock` (`VintageClock`: snapshot, `t`), and the blocks of the race, of times, of the kinds of race, of design and of commands with their props ([below](#the-blocks-of-the-race)). `builtinBlock(type)` gives a module, `null` for a type there is none of. `builtinBlocks(svelte, series, signup)` takes how the block `series` reads a series and how `signup-qr` reads the sign-up (`SignupReader`, from `lib/blocks/signupQr.ts`), the service's API by default.

`LayoutView` takes the files of a package's layout too (`files`, `LayoutDetail.files`: the address of each file by its path in the package, none for a layout built in) and hands them to each field. With `onmeasure`, which only the layout editor's preview gives, a grid reports where it drew its columns, rows and fields whenever that changes ([extensions.md](extensions.md#previews-of-other-extensions)). `BlockHost` gives the block the address of the image the placed block names (`blockImage(block, files)` in `hosting.ts`: `null` for a block without an image or one the package does not serve), as the source `image` of its context.

## The blocks of the race

The blocks a layout of one's own is made of first, built in, in `ui/src/views/blocks/` (the components) and `ui/src/lib/blocks/` (their logic and settings, tested with Vitest). Each reuses the pieces the views built in show the same thing with, so the same thing looks the same on every display:

| Block | Group | Shows | Lanes | Settings (all switches, default) | Props |
| --- | --- | --- | --- | --- | --- |
| `clock` | race | the race clock: the time left where the run has a time limit, else the time so far (`raceClock`, `clockText`), the caption of what it counts and a bar of the time done (`clockFace`) | no | `caption` on, `progress` on | snapshot, options, `t` |
| `laps` | race | the leader's laps, in a race over laps with the laps to drive after them, or the laps to go (`lapCount`) | no | `caption` on, `to_go` off | snapshot, options, `t` |
| `standings` | race | the standings as a list, leader first, of the lanes shown (`viewRows`): place, the lane's colour, the driver (`DriverName`, one line) and the columns switched on, with a heading; best laps in the colours of the lane cards, the gap (or the spread of a consistency race, `raceGapText`) only in a race, the finish and the marks of a knock-out race (`FinishMark`) in the gap's place | yes | `laps`, `last`, `best`, `gap`, all on | snapshot, lanes, options, `t` |
| `lane-cards` | race | the cards of the TV big screen (`LaneCards`), one per lane shown | yes | `pictures` (photo and car), `tiles` (best lap and gap with penalties and pit stops), `gauges` (tank and tires), all on | snapshot, lanes, speed, `t`, `parts` (worked out once per change of its settings, `readOnce`, as every card reads it) |
| `start-lights` | race | the start lights of the start mode (`StartLightsPanel` in the size `fill`) and below them the start marks of the lanes shown (`LaneStartMark` after the lane's name in its colour; `startLightsShown`) | yes | `dark` on (the lamps unlit while nothing is lit), `marks` on | snapshot, lanes, options, `t` |
| `status` | race | the race's state as the badge of the TV's head (`StateBadge`), with what matters most on top: a chaos switch holding the race, the finish once the first driver of a race has it (a chequered dot), the end (`raceStatus`) | no | none | snapshot, `t` |
| `logo` | design | the logo of the display's theme (`Logo`), or in its place the image the layout gives the block, and the track's (`TrackLogo`, when the display shows it) | no | `display` on, `track` on | snapshot, track logo, image, options |
| `header` | race | the head of the TV big screen (`TvHeader`), each part switched: the logos, the session, the weather, the state, the race clock (`headerParts`) | no | `logos`, `session`, `weather`, `state`, `clock`, all on | snapshot, track logo, options, `t` |
| `footer` | race | the foot of the TV big screen (`TvFooter`), each part switched: the fastest lap, the newest race event, the track (`footerParts`) | no | `fastest`, `event`, `track`, all on | snapshot, log, options, `t` |

- **Settings.** The fields are described with SlotPilot's texts in every language as their labels (`messageText`, `switchSetting` in `lib/blocks/settings.ts`), the same form as a package's field, so the layout editor shows them as it shows a plugin's. A block reads them from `options` (`isOn`), so a layout without settings shows a block as the table's defaults say. The TV big screen's layout gives its cards, its head and its foot none, so they show every part as before; a part switched off is left out of the element, which keeps its place and look (`{#if}` only).
- **Sizes.** The blocks of a single value or a list (`clock`, `laps`, `standings`) are a card in the surface colour (`BlockBox.svelte`, corner and padding in design pixels as the boxes of the timing tower, with the shared look of a caption, a bar of progress and a note of what there is nothing to show of now, `.block-note`). It and the fields of `start-lights`, `status` and `logo` are size containers: the content sizes itself to the field (`cqw`, `cqh`), the standings by their size in `em` as every list of a block ([below](#the-blocks-of-times-and-of-the-kinds-of-race)), at most 28 design pixels. In a row of `fit_rows` these blocks have no height of their own.
- **Shared pieces.** `StateBadge.svelte` is the badge of the TV's head, made a component for both (the dot's size its own, `--dot`); `StartLightsPanel.svelte` got the size `fill` and `dark` (`darkLamps` in `lib/startLights.ts`); the views built in look as before.
- **What is still the frame's.** The start lights over the whole screen stay the frame's and show over a layout too unless the display switches them off, or every variant of the layout has the block `start-lights` (`startLights: 'block'` in its entry).

## The blocks of times and of the kinds of race

The blocks of times and analysis (group `times`) and the extras of the kinds of race (group `extras`), built in as the blocks of the race are: components in `ui/src/views/blocks/`, logic and settings in `ui/src/lib/blocks/`, all settings switches. Each shows what a view built in or race control shows of the same thing, with the same pieces:

| Block | Group | Shows | Lanes | Settings (default) | Props |
| --- | --- | --- | --- | --- | --- |
| `last-laps` | times | the latest laps of each lane shown (`Standing.recent_laps_ms`, at most six), in the order of the race, newest first and bold, marked as the driver cockpit marks them (`recentLaps`: the fastest of all lanes, the own best, a slow lap); as many laps as keep the text at least 60 % as large as with one (`fittingLaps`) | yes | `marks` on | snapshot, lanes, options, `t`, area, unit |
| `best-laps` | times | the best lap of each lane shown, fastest first, its place among every lane (equal times share it) and the gap to the fastest (`bestLapRows`, `formatDelta`), in the colours of the lane cards | yes | `gap` on | snapshot, lanes, options, `t` |
| `lap-chart` | times | the lap times of the lanes shown over the laps, a line per lane in its colour, drawn as the analysis draws them (`timeScale`, `timeTicks`, `lapTicks`, `lapX`, `timeY` of `lib/lapTimeChart.ts`, which `analysis.ts` hands on), with the axes of times and laps | yes | `axes` on | snapshot, lanes, options, `t` |
| `sectors` | times | in practice and qualifying, the sectors of the lap under way of each lane shown (from `lap_clock.splits_ms`, `sectorTimes`), those not yet driven of the lap before faded, and below them those of the best lap (`best_sectors_ms`); a sector as fast as the best of every lane's best lap in the fastest lap's colour, as fast as the own best lap's in the personal best's | yes | `best` on | snapshot, lanes, options, `t` |
| `ghost` | times | the ghost bar of the driver views (`GhostBar`) of each lane shown, in lane order; says so when the display has the ghost off or the run is no practice or qualifying (`ghostNote`) | yes | none | snapshot, lanes, ghost, `t` |
| `best-notice` | times | a new track record, fastest lap or (if wished) personal best, large, for ten seconds after its race event came (`heardNotice`; a lesser notice does not take the place of a greater one shown); in between the fastest lap of the run, muted | no | `personal` off, `fastest` on | snapshot, options, `t`, `heard` |
| `fuel` | extras | the tank of each lane shown (`FuelBar`), the pit stops (`pitBadge`) and below, smaller, what the cockpit says (`fuelHint`, where the lane refuels); a run without fuel says so | yes | `hint` on, `pits` on | snapshot, lanes, options, `t` |
| `tires` | extras | the tires of each lane shown (`TireBar`) and above them the weather as the TV's head shows it (`WeatherBanner`); a run without tire wear says so | yes | `weather` on | snapshot, lanes, options, `t` |
| `heat-plan` | extras | the heats of a race in heats, a line each, as race control's heat plan has them (`heatTitle`, `heatStatus`, `entrantName`): title, state, the drivers beside their lanes' colours; the heat under way or next stands out | no | `driven` on (the heats driven) | snapshot, options, `t` |
| `bracket` | extras | the tournament bracket (`BracketTree` in its display look, the columns `bracketOf` gives, which the view `bracket` uses too), its design pixels those of a field of 1200 × 700 (`--v` from the field's size) | no | none | snapshot, `t` |
| `evening` | extras | the race evening under way as the screen between its sections shows it (`nextSectionText`, `planOf`): what comes next, then each section with its state | no | `next` on, `done` on (the sections driven) | snapshot, options, `t` |
| `series` | extras | the table of the series of setup's choice (`Snapshot.series_choice`), read without a login from `GET /api/series/{id}` (`load`) again whenever the series, its round or the race's state changes (`seriesWanted`); at most ten lines, the drivers of the lanes the display chose among them and standing out (`winnerRows`, `ownCompetitors`), under the series' name and round (`seriesTitle`) | no | `title` on | snapshot, lanes, options, `t`, `load` |

- **Lists.** The blocks of lines (`standings`, `last-laps`, `best-laps`, `sectors`, `fuel`, `tires`, `heat-plan`, `evening`, `series`) are each a `BlockList.svelte`: a box at the top of the field whose lines (`.list-line`, a heading `.list-heading`) have columns of fixed widths in `em` and the name taking what is left (`lib/blocks/list.ts`: `listTemplate`, `listSize`, the widths of the place, the lane's colour, a lap time and a count of laps), the text as large as lets the list fit the field, at most 28 design pixels. The shared classes of a line's cells (`.place`, `.lane`, `.name`, `.number`, `.fastest`, `.personal`, `.slow`, `.dim`, `.out`) hold for the cells only, not for what a cell holds, so a driver's name (`DriverName`) or a tank keeps its own look. A list may give the name more room (`name`, the evening's titles).
- **What a block keeps.** A snapshot carries only the latest laps and the splits of the lap under way. `lap-chart` keeps the laps it has seen since it was mounted (`followLaps`: at most the latest 50, starting again with a new run, a replay going back or laps missed); `sectors` keeps the splits it saw of the lap under way, to tell the last sector of a lap once it is done (`followSectors`). Both start empty when mounted again.
- **No way back to the directory.** `blockEntries.ts` takes each block's settings from `lib/blocks/`, and the directory of the views reads `blockEntries.ts` (a layout's capabilities), so nothing a block's logic imports may import `directory.ts`, not even in a roundabout way (as `lib/views/ghost.ts` and the analysis' `analysis.ts`, through `menu.ts`, do): the chart's axes are in `lib/lapTimeChart.ts` for that, and the block `ghost` asks `sectorsRun` which runs have the lap under way.
- **Race events.** `best-notice` hears the view's race events through `heard`, the block interface's `onAnnouncement`, and stops when unmounted.
- **What the frame still decides.** The ghost shows only where the display has it on: a layout with the block `ghost`, `cockpit-cards` or `cockpit-columns` offers it (`layoutCapabilities`), and the block `ghost` says so otherwise. The frame's screens (the bracket as a result between duels, the evening's plan, a heat's finish) still cover a layout as they cover every view its entry lets them cover (`covered`), so the blocks `bracket` and `evening` show while the race runs.

## The blocks of design

The blocks of the group `design`, built in as the others are (components in `ui/src/views/blocks/`, logic and settings in `ui/src/lib/blocks/`). Their settings are of other kinds than switches too: a text, a choice and a number, described with `textSetting`, `choiceSetting` and `numberSetting` and read with `textOf`, `chosen` and `numberOf` (`lib/blocks/settings.ts`), each valid value given or else the default, as `blockOptions` hands them on.

| Block | Shows | Settings (default) | Props |
| --- | --- | --- | --- |
| `logo` | see [The blocks of the race](#the-blocks-of-the-race); an image the layout gives it takes the place of the display's logo (`logosShown`) | `display` on, `track` on | snapshot, track logo, image, options |
| `text` | the club's own words (`textShown`): the text of the display's language (`text_de`, `text_en`, one per language of `languages`) where given, else the common one (`text`), at most 500 characters each, line breaks kept; in a size of design pixels (`TEXT_PIXELS`, so it has a height of its own in a row of `fit_rows`), aligned, on the page or in a box in the surface colour as the TV's foot | `text` empty, a text per language empty, `size` `title` (of `small`, `text`, `title`, `large`), `align` `left` (of `left`, `center`, `right`), `box` off | options, language |
| `image` | the image the layout gives the block, whole (`contain`) or filling the field (`cover`, `imageFit`); it lies over its field (absolute), so it takes the height the other blocks give a row of `fit_rows`; without an image, or when it cannot be loaded, nothing | `fit` `contain` | image, options |
| `time-of-day` | the time on the display's clock in its language, as large as the field allows, as the race clock's block (`BlockBox`), the date above it if wished (`timeOfDay`); it reads the clock again when the time shown changes (`nextChange`) | `seconds` off, `date` off | options, language |
| `signup-qr` | the QR codes of the guests' sign-up as the slide show shows them (`SignupPoster`), sized to the field: the Wi-Fi's first if one is set and wished, then the sign-up page's | `wifi` on | status, preview, options, `load`, `t` |
| `ticker` | a band of the newest race events of the view's log (`tickerItems`), newest first in the colour of the TV's newest event, in the look of the TV's foot; when wider than the band they run from right to left (`tickerRuns`), twice in a row so the band shows no gap, at 120 design pixels a second (`tickerSeconds`), not with `prefers-reduced-motion`; without events it says so (`blocks.ticker.none`) | `count` 5 (1 to 12), `move` on | log, options, unit, `t` |

- **Images of the package.** `image` and `logo` get the address of their image from `BuiltinBlockApi.image` ([Drawing a layout](#drawing-a-layout)); whatever draws a layout hands the files with it, so a preview of a draft hands those of the draft (`previewDetail` in `lib/layoutEditor.ts` gives them).
- **The sign-up.** A display learns of an opening from the status (`Status.signups.open`) and reads what the codes carry, the key and the Wi-Fi's name, from `GET /api/signup/codes` without a login (`Api.signupCodes`, `null` while closed), together with the address phones reach the service at (`GET /api/display-address`, `linkBase`, as the slide show's links): `readSignup(api, page)` in `lib/blocks/signupQr.ts`, the default `SignupReader` of `builtinBlocks.ts`. It reads when mounted and whenever the sign-up opens again (`signupWanted`: `read`, or `closed` while closed). The codes show whenever the sign-up is open, whatever the slide show's settings (its sign-up slide decides only about the slide); while it is closed the field stays empty. A preview shows the codes of an example opening (`SAMPLE_SIGNUP`). The parts besides the component are in `lib/blocks/signupQr.ts`, which imports no route (`linkBase` comes from `lib/displayAddress.ts`): `lib/signup.ts`, which `SignupPoster` uses, reaches `route.ts` ([No way back to the directory](#the-blocks-of-times-and-of-the-kinds-of-race)), so only the component may.
- **Languages.** The texts of a layout's settings are single texts; the block `text` takes one per language as settings of their own, so a layout shown on displays in several languages can say the same in each.

## The blocks of commands

The blocks of the group `commands` give commands. The chaos button and the phone are the views of those names (`ChaosView.svelte`, `PhoneView.svelte`, the same components with `block`, which fills the field instead of the screen: no page background or padding of their own, the phone scrolling in its field, the chaos button's label sized to the field); race control's buttons are a bar of their own (`RaceControlBlock.svelte`, the frame's snippet as the views show it, `ViewCommands.svelte`, in the middle of the field). None has settings.

| Block | Gives (`commands`) | Lanes | Props |
| --- | --- | --- | --- |
| `chaos-button` | `chaos`: chaos for everyone, also without a login, never in a preview or a replay; race control's buttons in its place where the layout has them there | no | snapshot, `t`, replay, `onchaos`, `commands`, recovery, lost, `block` |
| `race-control` | `race_control`: race control's buttons, shown only with a login as race control or administrator; the field stays empty without one | no | `commands` |
| `phone` | `race_control`: chaos for everyone, pause and resume only with race control's login, and the lane choice of the interface (`lanes.canChoose`, `lanes.choose`) | yes | as the phone view, with `block` |

- **Rights hang on the login, not on the layout.** `BlockContext` gives a block the view's commands through `blockCommands(commands, gives, controls)` in `viewContext.svelte.ts`: a block whose entry gives `none` gets no commands at all; one of `chaos` gets chaos (and the view's own checks: no chaos in a preview or a replay) and race control's buttons only where the layout has them in place of the chaos button (`controls` `chaos`); one of `race_control` gets every command, race control's buttons only where the layout has them in a block (`controls` `block`). What the view's commands give still follows the login (`phoneButtons`, `raceControl` only while the frame shows the buttons), so a layout never grants a right. `viewContext.test.ts` holds each case.
- **Where race control's commands show** (`layoutCapabilities`, `controls`), by the blocks every variant has, since the directory's entry is one for all variants and a variant without the block would leave race control without its buttons:
  - `race-control` in every variant: `block`. The buttons are in that block, never over the layout (`shownScreen`), and at any time while race control is logged in, also during a run (`showsRaceCommands`), as on the race page: they cover nothing. The keys work as on other views (`keyCommand`). A chaos button there stays a chaos button.
  - else the phone in every variant: `phone`, as the phone view: the frame's buttons over the layout but not beside the phone's own pause and resume; its lanes are picked on the display (`laneChoice: 'pick'`) and a lost connection sounds during a run (`lostConnection: 'during_run'`).
  - else the chaos button in every variant: `chaos`, as the chaos view: race control's buttons take the chaos button's place while nothing runs, not during a countdown or while a chaos switch is on, and there are no keys; a lost connection always sounds (`lostConnection: 'always'`). There is no arming screen: the first touch arms the page, as on other views.
  - otherwise `overlay`, as the TV big screen: race control's buttons lie over the layout while the race does not run, and a block `race-control` in some variant stays empty.
- **Commands from plugins' blocks** do not exist yet: a plugin's block gives `none`.

## Missing blocks

A layout may name a block there is none of: a type no block has, or later a plugin's block whose plugin was deleted, switched off or is too old. That is no error. The block's field stays empty (`BlockHosting` in the state `missing`), and the rest of the layout shows.

- An administrator logged in on the display (`login` is `admin`) sees a small puzzle icon in the field's top right corner, with the title and label “Block missing: <type>” (`view.block_missing`). Nobody else sees anything, so a display without a login never shows a hint.
- In a preview there is no hint (`login` is always `null` there, and `missingHint` asks for `preview` too): the layout editor marks the block itself.
- A block that throws when it mounts leaves its field empty too, without a hint.

## The TV big screen made of blocks

The TV big screen is the first view built in that is made of blocks. Its three parts are in `ui/src/views/blocks/`, and are the blocks `header`, `lane-cards` and `footer` ([Drawing a layout](#drawing-a-layout)):

- `TvHeader.svelte`: the view's head (`header.view-head`), the logos and the session's title on the left, the weather, the state and the race clock on the right (snapshot, track logo, `t`, and as a block its settings, every part on by default);
- `LaneCards.svelte`: the grid of the lanes' cards (`.cards`), one card per lane shown, in lane order (snapshot, lanes, speed, `t`);
- `TvFooter.svelte`: the view's foot, the fastest lap, the newest race event for ten seconds and the track's name (snapshot, log, `t`, and as a block its settings, every part on by default).

There is no component of the view any more. Its module (`builtinViews.ts`) mounts `LayoutView` with the view's layout, `builtinLayout('tv')`, which is also its entry's `layout` in the directory:

- **Drawn as a stack** in its old root, `.tv`: the size of one pixel of the 1600 × 900 draft (`--v`), the whole window, the padding and the flex column with its gap, the font and the page background, as a global rule in `layoutRoots.css`. The three parts are its children, each in a field with `display: contents`, so the page has the same elements and styles as when the view was one component, besides those fields, and `pnpm viewshots` shows it unchanged. Each part lays itself out as a child of that column: the cards take the room left (`flex: 1; min-height: 0` on `.cards`), the head and the foot their own height. The parts read `--v` from the root and set no size of the whole page themselves. The layout has only the variant `wide`; on an upright screen or a phone it is drawn the same, as the view was.
- **Copied** as a layout of one's own, it is a grid of 12 × 12 cells with the view's measures: padding 32 and 40, gap 24, the head in the first row and the foot in the last, both of their content's height (`fit_rows: [0, 11]`), and the cards in the ten rows between. A copy looks like the view, but is not the same to the pixel, as it is drawn as a grid.
- What the view can do stays its entry's (rain, slide show, track logo, the frame's overlay of race control's commands, and the rest); the layout does not change it.

Each part gets its props from its block's interface, which hands on the view's without a copy: the snapshot, the lanes, the speed, the track logo, the log and `t` follow the frame as before. `builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, and `builtinViews.test.ts` the view to its layout and the race events the frame hears to its foot.

## The timing tower made of blocks

The timing tower is made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)). Its two parts are in `ui/src/views/blocks/`, and are the blocks `tower-list` and `tower-side` of the group `race`, without settings of their own:

- `TowerList.svelte`: the board (`.board`), the session, the track, the weather and the state above the standings as a table, leader first, of the lanes shown, and the legend of the lap colours below (snapshot, lanes, speed, track logo, `t`, and the block's `area`). It works out its columns and the lines of the names for its area (`towerColumns`, `nameLines` in `lib/views/tower.ts`); in the tower that is the window, as before. Copied into a grid, it is the area of its field, which only sizes the columns, as the name takes what the others leave.
- `TowerSide.svelte`: the column beside it (`aside`), the race clock, the fastest lap and the race events, newest first, each in a box (snapshot, log, `t`). It is at least as high as its field (`min-height: 100%`), which changes nothing in the tower, where it stretches to the row anyway, and fills its field in a grid.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('tower')`:

- **Drawn as a stack** in its old root, `.tower`: the size of one pixel of the 1280 × 800 draft (`--v`), the whole window, the padding and the flex row with its gap, the font and the page background, as a global rule in `layoutRoots.css`. The board takes the room left (`flex: 1`), the column beside it its own width. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells with the view's measures: padding 28, gap 24, the board in the first eleven columns and the column beside it in the last, of its own width (`fit_columns: [11]`). In a grid the size of a design pixel is that of the 1600 × 900 reference, so a copy is a little smaller than the tower and may leave out the interval sooner; it is not the same to the pixel.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout and the race events the frame hears to its column.

## The driver cockpit made of blocks

The driver cockpit is made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)), of one part: its old root's only children are the cards of its lanes, one per lane shown, whose number the layout cannot know. That part is `ui/src/views/blocks/CockpitCards.svelte`, the block `cockpit-cards` of the group `race`, with lanes and without settings of its own: a panel per lane shown with only that driver's values (snapshot, lanes, speed, the display's ghost, `t`), in a grid of its own (`.cards`) of the columns and rows `cockpitGrid` gives for their number, with the old gap of 2 % of the window's shorter side. Each panel scales with its own size (`--u` from its container), as before. The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills the root's padding box in the cockpit and its field in a grid.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('cockpit')`:

- **Drawn as a stack** in its old root, `.cockpit`: the whole window, the padding of 2 % of its shorter side, a flex column, the font and the page background, as a global rule in `layoutRoots.css`; the grid of the cards, which the root was, is the part's own. The page has the root and the cards' grid where it had the root alone, which lays out the cards the same, and `pnpm viewshots` shows it unchanged. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells of the view's margin, padding 18 design pixels (2 % of the shorter side of the 1600 × 900 reference), the cards in all of it. On a screen of that shape it looks like the cockpit; on another the margin differs a little, so it is not the same to the pixel.
- The ghost: the cockpit's entry shows it (`ghost`), and a layout with the block `cockpit-cards` offers it too (`layoutCapabilities`), as the cards show the ghost bar under the last lap where the display has it on.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the part to its props, and `builtinViews.test.ts` the view to its layout.

## The cockpit in columns made of blocks

The driver cockpit in columns is made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)), of its old root's two children, both of the group `race` and without settings of their own:

- `cockpit-columns` (`ui/src/views/blocks/CockpitColumns.svelte`), with lanes: a column per lane shown with the cockpit's values (snapshot, lanes, speed, the display's ghost, `t`), in a grid of its own (`.columns`) of as many columns side by side as `laneColumns` gives for their number, with the old gap of 1.5 % of the window's width or 2 % of its height, the smaller. Each column scales with its own size (`--u` from its container), as before. The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the bar leaves of the root in the view and its field in a grid. The number of columns (`--columns`) is set on the grid itself, where the root had it; nothing else reads it.
- `track-power` (`ui/src/views/blocks/TrackPower.svelte`): the bar of the track power (`trackState`) and the state of the run, once across its width (snapshot, `t`), as high as its text.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('columns')`:

- **Drawn as a stack** in its old root, `.columns-view`: the whole window, the padding and gap of 1.5 % of its width or 2 % of its height, a flex column, the font and the page background, as a global rule in `layoutRoots.css`. The page has the same elements as before, and `pnpm viewshots` shows it unchanged. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells with the view's margin and gap, 18 design pixels each (2 % of the height of the 1600 × 900 reference), the bar in the last row, which fits its height (`fit_rows: [11]`), the columns in the eleven above. On a screen of that shape it looks like the view; on another the margin differs a little, so it is not the same to the pixel.
- The ghost: the view's entry shows it (`ghost`), and a layout with the block `cockpit-columns` offers it too (`layoutCapabilities`), as the columns show the ghost bar under the last lap where the display has it on.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout.

## The sport dials made of blocks

The sport dials are made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)), of their old root's two children, both of the group `race` and without settings of their own:

- `sport-header` (`ui/src/views/blocks/SportHeader.svelte`): the view's head (`header.view-head`), the logos and the session's title on the left, the weather, the state while the run is not running and the race clock on the right (snapshot, track logo, `t`). It is the TV's head in a smaller size (logos 44 design pixels high instead of 56) with the plain state pill of `app.css`, so it stays a block of its own rather than the block `header` with settings.
- `sport-dials` (`ui/src/views/blocks/SportDials.svelte`), with lanes: a card per lane shown with the lap time dial, the fuel gauge and the lap count on flip digits (snapshot, lanes, speed, `t`), in a grid of its own (`.cards`) of as many columns as `gridColumns` gives for their number, all dials on one scale around the fastest lap (`lib/views/sport.ts`). Each card scales with its own size (`--u` from its container) and has three forms by its shape, as before. The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the head leaves of the root in the view and its field in a grid.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('sport')`:

- **Drawn as a stack** in its old root, `.sport`: the size of one pixel of the 1600 × 900 draft (`--v`), the whole window, the padding of 28 and 40 and the flex column with its gap of 20, the font and the page background, as a global rule in `layoutRoots.css`. The page has the same elements as before, and `pnpm viewshots` shows it unchanged. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells with the view's measures: padding 28 and 40, gap 20, the head in the first row, which fits its height (`fit_rows: [0]`), the dials in the eleven below. A copy looks like the view, but is not the same to the pixel, as it is drawn as a grid.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout.

## The chronograph made of blocks

The chronograph is made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)), of its old root's two children, both of the group `race` and without settings of their own:

- `chrono-header` (`ui/src/views/blocks/ChronoHeader.svelte`): the view's head (`header.view-head`), the logos, the session's title, the state while the run is not running and the weather on the left, the legend of the marks on the watches (the best lap, the last lap) on the right (snapshot, track logo, `t`). It is smaller than the TV's head (logos 36 design pixels high, the state and the weather's pill at 16) and has a legend instead of the race clock, so it is a block of its own rather than the block `header` with settings. The smaller pills are a rule of the block now, no longer of the root.
- `chrono-watches` (`ui/src/views/blocks/ChronoWatches.svelte`), with lanes: a stopwatch per lane shown (snapshot, lanes, speed, `t`), in a grid of its own (`.watches`) of as many columns as `gridColumns` gives for their number, all watches at the same pace (`lib/views/chrono.ts`, which also times the lap under way in the browser, `RunningLaps`). The grid takes the room left in a column (`flex: 1; min-height: 0`), so it fills what the head leaves of the root in the view and its field in a grid.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('chrono')`:

- **Drawn as a stack** in its old root, `.chrono`: the size of one pixel of the 1600 × 900 draft (`--v`), the whole window, the padding of 24 and 40 and the flex column with its gap of 16, the font, the page background and `overflow: hidden`, as a global rule in `layoutRoots.css`. The page has the same elements as before, and `pnpm viewshots` shows it unchanged. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells with the view's measures: padding 24 and 40, gap 16, the head in the first row, which fits its height (`fit_rows: [0]`), the watches in the eleven below. A copy looks like the view, but is not the same to the pixel, as it is drawn as a grid.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout.

## The vintage board made of blocks

The vintage board is made of blocks as the TV big screen is ([above](#the-tv-big-screen-made-of-blocks)), of its old root's two children, both of the group `race` and without settings of their own:

- `vintage-board` (`ui/src/views/blocks/VintageBoard.svelte`), with lanes: the board (`.main`), its badge with the session and the state while the run is not running, the weather and the track logo on top, and below it a panel per lane shown with the driver, the place and the gap, a meter of the last lap against the driver's own average, the tank meter and the laps on flip digits (snapshot, lanes, speed, track logo, `t`), in a grid of its own (`.panels`) of the columns `panelColumns` gives for their number. Each panel scales with its own size (`--u` from its container), as before. The board takes the room left in the root's row (`flex: 1`) and fills its field in a grid, as a column. It sets the board's ink (`--vintage-ink`) itself, the colour it has from the root in the view, so that a copy keeps it.
- `vintage-clock` (`ui/src/views/blocks/VintageClock.svelte`): the race clock beside it (`aside.board`), its dial of the time or laps done (`clockFace` in `lib/views/vintage.ts`), the time or laps as numbers and the fastest lap (snapshot, `t`). It is at least as high as its field (`min-height: 100%`), which changes nothing in the view, where it stretches to the row anyway, and fills its field in a grid.

Both keep the board's palette (`--vintage-*`) and read no leader colour; the winner screen in the vintage look (`resultLook`, `.screen.vintage` in `ResultFrame.svelte`) and the bracket's prop `vintage` are as before.

There is no component of the view any more. Its module mounts `LayoutView` with `builtinLayout('vintage')`:

- **Drawn as a stack** in a root of the class `vintage-view`: the size of one pixel of the 1600 × 900 draft (`--v`), the whole window, the padding of 28 and 40 and the flex row with its gap of 24, the font, the board's paper as the page background (`--page-bg: var(--vintage-bg)`, so no background image of a theme shows), its ink and `overflow: hidden`, as a global rule in `layoutRoots.css`. The view's root was `.vintage`, which is also the class of the winner screen in the vintage look; as a global rule it would style that screen too, so the root has a class of its own, and the page is otherwise the same. `pnpm viewshots` shows it unchanged. The layout has only the variant `wide`; on an upright screen it is drawn the same, as the view was.
- **Copied**, it is a grid of 12 × 12 cells with the view's measures: padding 28 and 40, gap 24, the board in the first eleven columns and the race clock in the last, of its own width (`fit_columns: [11]`). A copy lies on the page background of the theme, not on the board's paper, and is not the same to the pixel, as it is drawn as a grid.

`builtin.test.ts` holds the layout to the service's rules and to blocks built in, `directory.test.ts` the entry to it, `builtinBlocks.test.ts` the parts to their props, and `builtinViews.test.ts` the view to its layout.

## The version

There is one version for everything: the extension interface's `api`, `EXTENSION_API` in the store and `extensionApi` in the UI (the `api` of `schemas/slotpilot.design-values.json`, held equal by a Rust test). The view interface reports it as `view.api`, `VIEW_API` in `viewApi.ts` (a Vitest holds them equal); there is no file and no number of its own.

- A layout or a view of a package will name it in its manifest (`"api": 1`) as a theme does. A newer package is not loaded; an older layout is brought up to date, an older view may be treated more strictly. The module of a view carries no version of its own and can read `view.api`.
- Until views of packages come, the interface is internal and changes to it do not raise the version. Once it is published, every change to `ViewApi` raises it, additions included.

## One window, no isolation

Views of packages will run as ES modules in the page's own window, mounted the same way as the built-in ones. In the browser nothing isolates them:

- A view can do all that the person logged in may: it can call the API with their cookie (as an administrator: settings, users, backups), send commands over the WebSocket, and read and change the page.
- The permissions of packages only bind code in the service. For code in the browser, the administrator's installing it is the decision to trust it.
- That a view only shows is therefore a rule of the interface, not a security boundary. The interface has no commands, and guard tests (`viewApi.test.ts`) hold `viewApi.ts` to that and to `import type` from the texts, forms, protocol, ghost and speed, with the version as its one value import; `blockApi.test.ts` holds the interface of blocks the same way.
- The service serves no JavaScript from packages today.
- The pages carry a content security policy ([architecture.md](architecture.md#the-content-security-policy-of-the-pages)): scripts, styles, fonts, images, sounds, frames and connections only from the service itself (`'self'`, and `data:`/`blob:` addresses the page makes). A module of a view or block of a package must therefore come from the service (its package's files) and load what it needs from there: it cannot import code, fetch data or show images from other sites. It shields nothing within the service; it only keeps other network destinations out. Inline scripts and `eval` are refused; inline styles are allowed.
