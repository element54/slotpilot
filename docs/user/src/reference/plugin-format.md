# Plugin format

A plugin is an extension package of the kind `plugin`: a folder with a manifest, `extension.json`, and its files. It brings race views and blocks of its own, written in JavaScript that the browser loads, and settings of its own. A plugin view stands in the view chooser beside those that come with SlotPilot; a plugin block can be placed in a layout like the clock or the standings (see [Own race views](../race-control/own-layouts.md)). This page describes what the folder and the manifest may hold, so that you can write a plugin or check one you were given.

A plugin is put on an installation the same way as a theme or a layout: uploaded as a ZIP file on the **Extensions** page, or its folder copied into `extensions` in the data folder. A new plugin starts switched off; an administrator switches it on, fills in its settings and reads its log on the **Plugins** tab (see [Plugins](../operations/plugins.md)).

> **Plugins are new.** Once a plugin is switched on, its views stand in the view chooser under **Plugins** and in the menu, and its blocks in the palette of the layout editor (see [In the browser](#in-the-browser)).

> **Only install plugins you trust.** A plugin's code runs in the browser of every display and page that shows one of its views or blocks, with the login of whoever is signed in there.

## What a plugin can do

A plugin shows: its views and blocks get the same live data of the race, the same design values and their own settings as the views and blocks that come with SlotPilot. In this version, that is all. The format already names what later versions add, so that a plugin made for one of them says why it does not load here:

- code that runs in the service and reacts to the race (`service`),
- a race format of its own (`format`),
- HTTP requests to other devices or services (`http`),
- secret settings, such as a password or a key (`secret`),
- rights beyond reading (`role`: `race_control`, `admin`).

A plugin that asks for any of these is refused with the reason `feature_missing`, with the value that asks for it. Until then, a program of your own can talk to SlotPilot over the [API](api.md) with an API token.

## The folder

```text
lap-board/
├── extension.json
├── LICENSE.txt
├── web/
│   ├── board.js
│   ├── split.mjs
│   ├── laps-block.js
│   └── board.css
├── sounds/
│   └── go.ogg
└── data/
    └── tracks.json
```

- The folder's name is the plugin's `id`.
- Besides what any package may hold (images, fonts and texts, see [Theme format](theme-format.md#the-folder)), a plugin may hold:
  - JavaScript modules (`.js`, `.mjs`) and stylesheets (`.css`) in UTF-8, up to 2 MiB each;
  - sounds (`.ogg`, `.mp3`, `.wav`), up to 2 MiB each, whose content must begin like a sound of its type;
  - data (`.json`), up to 1 MiB each, which must be JSON.
- Extensions are in lower case. Any other file, such as `.html`, `.ts` or `.wasm`, keeps the whole plugin from loading. A theme, a layout or a certificate design may not hold scripts, stylesheets, sounds or data.
- Names of files and folders use only `A-Z a-z 0-9 . _ -` and do not start with a dot; a path has at most 4 parts and 120 characters. All files together may have 50 MiB, at most 200 of them.

## The manifest

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "kind": "plugin",
  "id": "lap-board",
  "name": "Lap board",
  "version": "1.0.0",
  "author": "The club",
  "license": "MIT",
  "plugin": {
    "role": "read",
    "features": [],
    "settings": [
      { "type": "text", "key": "club", "label": { "en": "Club name", "de": "Vereinsname" }, "max_length": 40 }
    ],
    "views": [
      { "title": { "en": "Lap board", "de": "Rundentafel" }, "module": "web/board.js", "lanes": true },
      { "name": "split", "title": "Split board", "module": "web/split.mjs", "shape": "tall",
        "settings": [ { "type": "number", "key": "rows", "label": "Rows", "default": 8, "min": 2, "max": 20 } ] }
    ],
    "blocks": [
      { "name": "laps", "title": { "en": "Last laps", "de": "Letzte Runden" }, "module": "web/laps-block.js",
        "size": { "min": [2, 1], "preferred": [4, 3] }, "lanes": true }
    ]
  }
}
```

| Field | What it holds |
|---|---|
| `format` | always `slotpilot.extension` |
| `api` | the version of the extension interface the plugin was made for, `1`. A plugin loads only on a SlotPilot of the same version (`api_mismatch` otherwise): additions to the interface keep the version, only a change that would break plugins raises it |
| `kind` | `plugin` |
| `id` | 1 to 40 of `a-z 0-9 -`, not starting with `-`, equal to the folder's name. Not one of the ids a theme may not have either: `standard`, `new`, `copy`, `light`, `dark`, the old name of a race view (`tv`, `tower`, `cockpit`, …; see [Theme format](theme-format.md#the-manifest)), nor starting with `slotpilot-` |
| `name` | 1 to 60 characters, shown in lists |
| `version` | up to 40 of `A-Z a-z 0-9 . + -`, starting with a letter or digit, e.g. `1.0.0` |
| `author`, `license` | optional texts, up to 100 characters each |
| `description` | an optional text, up to 500 characters |
| `plugin` | what the plugin brings (below) |

The machine-readable description is the JSON schema [`slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json), with examples beside it: `extension.v1.plugin.json` has views, a block and settings, and `extension.v1.plugin-minimal.json` is a plugin with one block and nothing else.

## What the plugin brings

| Key | What it holds |
|---|---|
| `role` | the rights it needs: `read`, what anyone sees without a login. `race_control` and `admin` are for a later version. Optional; `read` if left out |
| `features` | the additions to the interface it needs, by name (a lowercase letter and up to 39 of `a-z 0-9 _`), at most 32. A plugin that needs one this SlotPilot does not have is not loaded (`feature_missing`). This version has none yet: version 1 is the first. Optional |
| `settings` | its own settings, which an administrator fills in: fields of the kinds `text`, `number`, `choice` and `switch` (see [Settings](#settings)). Optional |
| `views` | up to 20 race views (below). Optional |
| `blocks` | up to 40 blocks (below). Optional |
| `http` | for a later version: the addresses it sends requests to. An empty list is taken |
| `service`, `format` | for a later version: code in the service, a race format |

A plugin brings at least one view or block. Nothing else may stand in `plugin`.

## Views

| Key | What it holds |
|---|---|
| `name` | 1 to 40 of `a-z 0-9 -`, starting with a letter or digit. The view's id is the plugin's id, a dot and its name (`lap-board.split`). One view may have no name: its id is the plugin's id (`lap-board`) |
| `title` | its name in the chooser and the menu, 1 to 60 characters, or one per language (see [Texts](#texts)); required |
| `note` | a line on its tile in the chooser, up to 200 characters; optional |
| `module` | the JavaScript module of the package that draws it (`.js` or `.mjs`); required |
| `shape` | the screen it is made for: `wide` (the default), `tall` or `phone` |
| `lanes` | `true` if it shows lanes, so that a display's lane choice applies to it; `false` if left out |
| `settings` | its own settings, which a link or a preset gives: fields of the kinds `text`, `number`, `choice`, `color` and `switch`. Optional |

## Blocks

| Key | What it holds |
|---|---|
| `name` | 1 to 40 of `a-z 0-9 -`, starting with a letter or digit; required. A layout names the block by the plugin's id, a dot and this name (`lap-board.laps`; see [Layout format](layout-format.md#blocks)) |
| `title` | its name in the editor's palette, 1 to 60 characters, or one per language; required |
| `note` | a line in the palette, up to 200 characters; optional |
| `module` | the JavaScript module of the package that draws it (`.js` or `.mjs`); required |
| `size` | in cells of a layout's grid, `[columns, rows]`, each 1 to 24: `min`, the smallest field it fits in, and `preferred`, the field it gets when placed, not smaller than `min`. Both, or `size` left out for `[1, 1]` and `[3, 2]` |
| `lanes` | `true` if it shows lanes; `false` if left out |
| `settings` | its own settings, which a layout gives: fields of the kinds `text`, `number`, `choice`, `color` and `switch`. Optional |

Names are given once among the views, and once among the blocks.

## In the browser

A display loads the module of a view or block when it first shows it, from SlotPilot itself, at an address that names the version of the plugin's files (`/api/extensions/<id>/v/<checksum>/web/board.js`). A module may import the other modules of its package by relative paths (`import { rows } from './rows.js'`), and load its stylesheets, images, sounds and data the same way. It cannot load code, data or images from other sites: the pages of SlotPilot do not let them in.

A module exports a function `mount(target, view)`, or a default export with one. SlotPilot calls it with the element to draw in and what the view or block is given (the race as it stands, the lanes shown, the look, its own settings, the settings of the plugin in `view.plugin.settings`, helpers to write times and lane names), and it returns an object with `unmount()`, which takes away all it drew and ended. A block is given the size of its field besides.

`view.api` is the version of this interface (`1`). It rises only with a change that breaks plugins; what is added keeps it, and a plugin asks for an addition with `view.has(name)`, or names it in `features` when it cannot do without (see [What the plugin brings](#what-the-plugin-brings)).

When a module cannot be loaded, has no `mount`, takes longer than 5 seconds to load, or throws when it is shown, the display goes on: a view says that it cannot be shown, a block leaves its field empty. An administrator logged in on that display sees a small mark in the block's field, "Block failed: …", and the error, with its file and line, goes into the plugin's log. Nobody else sees anything.

### Writing the modules

Two things help with writing a plugin's modules:

- **The type file.** Every SlotPilot serves the TypeScript types of what a view and a block are given, and of the race data they read, at `/slotpilot-plugin.d.ts` (for example `http://192.168.1.20:8080/slotpilot-plugin.d.ts`): the file of its own version. Save it beside your plugin's folder, not in it (a plugin may not hold `.ts` files). An editor that knows TypeScript then completes and checks your JavaScript: start each module with `// @ts-check`, name the types in a comment, `/** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */`, and add a `jsconfig.json` beside the type file that maps that name to it:

  ```json
  { "compilerOptions": { "checkJs": true, "module": "esnext", "moduleResolution": "bundler",
                         "paths": { "slotpilot-plugin": ["./slotpilot-plugin.d.ts"] } } }
  ```

  Nothing of this reaches the browser: the comment is no import. `tsc -p jsconfig.json --noEmit` checks every module at once.
- **An example.** [`examples/plugins/board-view`](https://github.com/element54/slotpilot/tree/main/examples/plugins/board-view) in SlotPilot's repository is a plugin with a view, a lap board, and a block with the latest race event. It uses its settings, the live race, the race events and the theme's colours, loads a stylesheet of its own and takes away all it added when it is taken down. Zip its folder and upload it to try it. The `jsconfig.json` beside it does the same for the type file in the repository.

## Settings

Settings are described as a list of fields, from which SlotPilot makes a form. Fields can be put under a heading with a group: `{"type": "group", "key": "look", "label": "Look", "help": "…", "fields": […]}` (no group within a group). A form has at most 32 fields, those in groups counted too.

Every field has:

| Key | What it holds |
|---|---|
| `type` | its kind (below); required |
| `key` | where its value goes: a lowercase letter and up to 31 of `a-z 0-9 _`; each key once in a form, groups' keys included; required |
| `label` | its label, up to 100 characters, or one per language; required |
| `help` | a line below it, up to 500 characters; optional |
| `required` | `true` if it may not be left empty |
| `placeholder` | what the empty field shows, up to 500 characters; optional |

And by its kind:

| Kind | Keys | What it holds |
|---|---|---|
| `text` | `default`, `max_length` | a line of text; `max_length` 1 to 10000, the default within it (and at most 500 characters) |
| `number` | `default`, `min`, `max`, `step`, `unit` | a number; `step` above 0, the value `min` (or 0) plus a whole number of steps; `unit` a short text shown after the field. The default lies within `min` and `max` and on a step |
| `choice` | `default`, `options` | one of 1 to 50 options, each `{"value": …, "label": …}`, the value 1 to 40 characters and each once; the default one of them; `options` required |
| `color` | `default`, `alpha` | a colour in hex: `#rgb`, `#rrggbb`, or `#rrggbbaa` with `"alpha": true` |
| `switch` | `default` | on or off; off unless the default is `true` |

Nothing else may stand in a field.

## Texts

A title, a note, a label, a help line or a unit is either one text for every language, or one per language: `{"en": "Lap board", "de": "Rundentafel"}`, with codes such as `en`, `de` or `pt-BR`, up to 20 of them. SlotPilot shows the text in the language of the page, else the English one, else any.

## The checksum

SlotPilot works out a checksum of every package from all its files: their paths and the SHA-256 of their contents. Any change to a file, a renamed file or one more file changes it. It tells one version of a plugin's code from another.

## Checks

SlotPilot checks a plugin whenever it reads it. A plugin that breaks a rule is not loaded; an upload is refused, and a plugin copied in by hand is listed with its problem. The reason is one of those listed for [`extension_invalid`](errors.md#extension_invalid), with the value where it was found, named as in the manifest, e.g. `plugin.views[0].module`:

- `feature_missing`: the plugin asks for what this version cannot do yet (see [What a plugin can do](#what-a-plugin-can-do)), or for a feature it does not have;
- `api_mismatch`: made for another version of the extension interface;
- `unknown_value`: a key the format does not know, in `plugin`, a view, a block, a field or an option;
- `bad_value`: a value of the wrong form or out of its range; a name or a key given twice; a view without a name besides another one; a block's preferred size smaller than its `min`; a field of a kind its place does not take; a default that does not keep its field's rules; neither a view nor a block;
- `bad_color`: a colour field's default that is not hex, or of 8 digits without `alpha`;
- `bad_manifest`: no `plugin`, or one that is not an object;
- `missing_file`: a module the plugin names that is not in the package; `wrong_file_kind`: a module that is no `.js` or `.mjs`; `forbidden_file`: a file of a type a plugin may not hold; `type_mismatch`: a file whose content does not fit its extension (a script that is no UTF-8, a sound that does not begin like one, data that is no JSON);
- `reserved_id`: an id that belongs to SlotPilot, such as `tv` or one starting with `slotpilot-`.
