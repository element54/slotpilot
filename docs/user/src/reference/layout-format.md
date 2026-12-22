# Layout format

A layout is a part of an extension package: a folder with a manifest, `extension.json`, and the images it names; one package may hold several layouts, and themes, certificate designs and plugins beside them. It describes a race view of your own: blocks, small views such as the clock, the standings or the lane cards, placed on a grid.

A layout can have three variants, for wide screens, for tall ones and for phones. The editor on the **Layouts** tab writes all of this for you (see [Own race views](../race-control/own-layouts.md)); this page describes what the manifest may hold, so that you can write a layout by hand or check one you were given.

A layout is put on an installation the same way as a theme: uploaded as a ZIP file on the **Installed** tab of the **Extensions** page, or its folder copied into `extensions` in the data folder (see [Themes and extensions](../operations/themes-and-extensions.md)). SlotPilot lists layouts on the **Layouts** tab of the extensions page ([Layouts](../operations/themes-and-extensions.md#layouts)) and shows each that is switched on as a race view. Other programs can read, make, change and switch layouts over the [API](api.md).

## The folder

```text
club-tv/
├── extension.json
├── LICENSE.txt
└── images/
    ├── club.svg
    └── sponsor.png
```

- The folder's name is the package's `id`.
- Besides `extension.json` a package may hold images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.svg`), fonts (`.woff2`, `.woff`, `.ttf`, `.otf`) and texts (`LICENSE…`, `.txt`, `.md`), with extensions in lower case; code only if it holds a plugin. Any other file, such as `.js`, `.html` or `.css` in a package without a plugin, keeps the whole package from loading.
- Names of files and folders use only `A-Z a-z 0-9 . _ -` and do not start with a dot; a path has at most 4 parts and 120 characters.
- An image may have at most 10 MiB and 8192 pixels a side; all files together 50 MiB, at most 200 of them.

These are the same rules as for a theme ([Theme format](theme-format.md#the-folder)).

## The manifest

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "id": "club-tv",
  "name": "Club TV",
  "version": "1.0.0",
  "author": "The club",
  "license": "CC-BY-4.0",
  "layouts": [{
    "id": "tv",
    "name": "Club TV",
    "variants": {
      "wide": {
        "columns": 12, "rows": 12, "fit_rows": [0, 11], "padding": [32, 40], "gap": 24,
        "blocks": [
          { "block": "header", "x": 0, "y": 0, "w": 12, "h": 1, "settings": { "weather": true } },
          { "block": "lane-cards", "x": 0, "y": 1, "w": 12, "h": 10 },
          { "block": "image", "x": 9, "y": 11, "w": 3, "h": 1, "image": "images/sponsor.png", "settings": { "fit": "contain" } },
          { "block": "3d-board/board.wind", "x": 0, "y": 11, "w": 9, "h": 1 }
        ]
      },
      "tall": {
        "columns": 6, "rows": 16, "fit_rows": [0], "padding": [24, 24], "gap": 16,
        "blocks": [
          { "block": "header", "x": 0, "y": 0, "w": 6, "h": 1 },
          { "block": "lane-cards", "x": 0, "y": 1, "w": 6, "h": 13 },
          { "block": "logo", "x": 0, "y": 14, "w": 6, "h": 2, "image": "images/club.svg" }
        ]
      },
      "phone": {
        "columns": 1, "rows": 4,
        "blocks": [
          { "block": "clock", "x": 0, "y": 0, "w": 1, "h": 1 },
          { "block": "standings", "x": 0, "y": 1, "w": 1, "h": 3 }
        ]
      }
    }
  }]
}
```

| Field | What it holds |
|---|---|
| `format`, `api`, `id`, `name`, `version`, `author`, `license`, `description` | the package, as for every package ([Theme format](theme-format.md#the-manifest)) |
| `layouts` | the layouts of the package, each with its `id` (given once in the package) and `name` beside its `variants` (below) |
| `themes`, `certificates`, `plugins` | other parts of the package, if any |

A layout is known as `<package id>/<layout id>`, the one above as `club-tv/tv`: so it is named in links (`/view/club-tv/tv`), presets and the API. A layout made or copied with the editor goes into a new package or a package made here, its id made from its name (`club-tv/club-tv`).

Nothing else may stand in the manifest, in a layout, in a variant or in a block.

The machine-readable description is the JSON schema [`slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json), with examples beside it: `extension.v1.layout.json` has every variant, and `extension.v1.layout-starter.json` is the layout a new one starts with (the logo, the clock with the weather, the lane cards and, upright and on a phone, the standings).

## Variants

A layout holds `variants`, each a grid with its blocks:

| Variant | Drawn on | Made for (design pixels) |
|---|---|---|
| `wide` | screens at least as wide as high; required | 1600 × 900 |
| `tall` | screens higher than wide; optional | 900 × 1600 |
| `phone` | screens higher than wide and narrower than 600 pixels; optional | 390 × 844 |

A variant that is left out is replaced by `tall`, else by `wide`. A layout always fills the whole page: design pixels are drawn as large as the screen allows, so a variant looks the same on a small and a large screen of its shape.

## The grid

| Key | What it holds |
|---|---|
| `columns`, `rows` | how many columns and rows, 1 to 24 each; required |
| `fit_rows`, `fit_columns` | rows and columns, counted from 0, that take the size of their content, e.g. a header row; each named once. The other rows and columns share the room left equally. None if left out |
| `padding` | the room around the grid in design pixels: `[top and bottom, left and right]`, each 0 to 200; `[0, 0]` if left out |
| `gap` | the room between two cells in design pixels, 0 to 200; 0 if left out |
| `blocks` | up to 40 blocks, drawn in their order; required |

## Blocks

Each block covers a rectangle of cells:

| Key | What it holds |
|---|---|
| `block` | the type of block (below); required |
| `x`, `y` | the first column and row it covers, counted from 0; required |
| `w`, `h` | how many columns and rows it spans, at least 1; required. The block lies wholly on the grid |
| `image` | only for the blocks `image` and `logo`: an image of the package; optional |
| `settings` | the block's own settings; optional |

Blocks may overlap: a later block is drawn over an earlier one.

The type of a block is either one that comes with SlotPilot, a name of `a-z 0-9 -` starting with a letter (such as `clock`, `standings`, `lane-cards`), or one of a plugin, the plugin's id (`<package id>/<plugin id>`), a dot and the block's name (such as `3d-board/board.wind`). A block SlotPilot does not know, for example one of a plugin that is not installed or switched off, leaves its cells empty; that is no error, and the layout loads.

The blocks that come with SlotPilot, and the settings each takes, are listed in [Own race views](../race-control/own-layouts.md#the-blocks).

`settings` holds up to 32 settings. Each key is a lowercase letter and up to 31 of `a-z 0-9 _`; each value is a text of up to 500 characters, a number, or `true` or `false`. Which settings a block takes depends on the block: one it does not know is passed over, and a value it cannot use gets its default.

## Checks

SlotPilot checks a layout whenever it reads it. A layout that breaks a rule is not loaded; an upload is refused, and a layout copied in by hand is listed with its problem. The reason is one of those listed for [`extension_invalid`](errors.md#extension_invalid), with the value where it was found, named as in the manifest, e.g. `layouts[0].variants.wide.blocks[3].x`:

- `unknown_value`: a key the format does not know, in the layout, a variant or a block, also a variant of another name or an `image` on a block other than `image` and `logo`;
- `bad_value`: `variants` or `wide` missing; a number that is not a whole number of its range; a row or column of `fit_rows` or `fit_columns` that is not on the grid or named twice; `padding` that is not two numbers; too many blocks; a type of block of another form; a block that reaches past the edge of the grid (told at `x` or `y`); settings of another form or too many;
- `bad_manifest`: a layout that is not an object, or without its `id` or `name`;
- `missing_file`: an image the layout names that is not in the package; `wrong_file_kind`: a file that is no image; `type_mismatch`: a file whose content does not fit its extension;
- `reserved_id`: an id that belongs to SlotPilot, such as `tv` or one starting with `slotpilot-`.
