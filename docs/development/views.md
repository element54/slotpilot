# Race views

How SlotPilot knows its race views: the directory of the views, with an entry per view that says what the view is and what it can do.

## Overview

A race view is a page a display shows, `/view/<id>?…` ([ui.md](ui.md#race-views) describes the views, their links and presets). The frame around a view, `ui/src/views/ViewPage.svelte`, keeps what every view shares: the connection, the lanes, sound and announcements, the slide show, the winner and heat screens, race control's commands, the replay bar and the warning of a lost connection. What differs from view to view is not asked by a view's name but read from its entry in the directory:

- `ui/src/lib/views/viewIds.ts`: the names of the views built in and their order, and their ids; no imports, so that the scripts under `ui/scripts/` read it too.
- `ui/src/lib/views/directory.ts`: the entries and the lookups, pure TypeScript (Lucide icons, `viewIds.ts` and types only), tested in `directory.test.ts`.

Every view is built in for now. Layouts and views of packages are to become entries beside them.

## The directory

### The names and the ids

`viewIds.ts` holds `builtinViewNames`, the short names of the ten views built in (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `bracket`, `chaos`) in the order of the arrow keys and the menu, and `builtinViewId(name)`, the id of each. For now the id is the short name itself. `shortName(id)` gives the short name back (an id without `slotpilot-`), as i18n keys (`view.design.<name>`) and picture files (`design-<name>-<mode>.png`) use it.

The module has no imports and only TypeScript that can be stripped (`erasableSyntaxOnly`): the screenshot scripts run under plain Node and import it as `../src/lib/views/viewIds.ts`. They read only this module, never `directory.ts`, which needs Svelte components for its icons. `pnpm check` (`tsc -p tsconfig.node.json`) checks it as the scripts load it.

### An entry

`ViewEntry` in `directory.ts`:

| Field | Meaning |
| --- | --- |
| `id` | the id links, presets and the menu use (`ViewId`) |
| `aliases` | older names still understood in links and presets, never written and never to be dropped (none yet) |
| `kind` | `builtin` (later also layouts and views of packages) |
| `names` | the i18n keys of its name (`title`, as in the menu), its tile in the chooser (`tile`) and the tile's note (`note`) |
| `group` | its group in the chooser: `big`, `driver`, `analog` or `other` |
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
| `controls` | where race control's commands show: the frame's `overlay`, beside the `phone`'s own buttons, in the bracket's `footer`, or in place of the `chaos` button (without keys) |
| `arming` | the display is armed first, before it acts on a press |
| `hint` | a line the chooser shows under the tiles while it is chosen, or `null` |
| `settings` | its own settings as a form description ([ui.md](ui.md#forms-from-a-description)); empty for those built in |

The views built in:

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

They are synchronous, and the lists are made once, so they cost nothing on a display. A link with an unknown id opens the chooser, a preset with one shows the first entry.

The functions that asked by name before keep their names and read the directory: `showsLanes`, `showsTrackLogo` (`route.ts`), `hasGhost` (`ghost.ts`), `hasRainEffect` (`rain.ts`), `hasSlideshow` (`slideshow.ts`), `warnsOfLostConnection` and `alarmAudible` (`connectionAlarm.ts`), `showsRaceCommands` and `keyCommand` (`raceCommands.ts`), `stepDesign` (`switch.ts`) and `previewSize` (`lib/preview.ts`). `designs`, `rotation` and `replayDesigns` in `route.ts` are lists made from the directory, and `Design` is the type of the ids of the views built in (`BuiltinViewId`).

### Ids and packages

Every id and every alias is reserved for packages: no package in the data folder may take one (`RESERVED_IDS` and `BUILTIN_PREFIX` in `crates/slotpilot-store/src/extensions.rs`, mirrored in `ui/src/lib/appearance/validate.ts`). The tests hold the directory to the mirror (each id passes `isValidId` and `isReservedId`; each alias is in `RESERVED_IDS`, none is an id, none comes twice), and `validate.test.ts` holds the mirror to the service by reading `extensions.rs` as text. The five names of the certificate designs built in are reserved only for certificate designs (`is_reserved_for`), not in the mirror.
