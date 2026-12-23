# Theme format

A theme is a part of an extension package: a folder with a manifest, `extension.json`, and the fonts and images it names. One package may hold several themes, and layouts, certificate designs and plugins beside them.

This page describes the manifest of every package and what a theme may hold, so that you can write a theme by hand or check one you were given. How to put a theme on your installation is on [Themes and extensions](../operations/themes-and-extensions.md).

## The folder

```text
club-colours/
├── extension.json
├── LICENSE.txt
├── fonts/
│   └── club-sans.woff2
└── images/
    ├── logo.svg
    ├── logo-white.svg
    └── track.jpg
```

- The folder's name is the package's `id`.
- Besides `extension.json` a package may hold fonts (`.woff2`, `.woff`, `.ttf`, `.otf`), images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.svg`) and texts (`LICENSE…`, `.txt`, `.md`), with extensions in lower case; a package with a plugin also its code and what goes with it ([Plugin format](plugin-format.md#the-folder)). Any other file, such as `.js`, `.html` or `.css` in a package without a plugin, keeps the whole package from loading.
- Names of files and folders use only `A-Z a-z 0-9 . _ -`, do not start with a dot and are no name Windows keeps for a device (`con`, `prn`, `aux`, `nul`, `com1` to `com9`, `lpt1` to `lpt9`, also with an extension, such as `aux.svg`); a path has at most 4 parts and 120 characters.
- A font may have at most 5 MiB, an image 10 MiB and 8192 pixels a side, a text 1 MiB; all files together 50 MiB, at most 200 of them.

## The manifest

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "id": "club-colours",
  "name": "Club colours",
  "version": "1.0.0",
  "author": "The club",
  "description": "The club's colours, its own font and logo.",
  "license": "CC-BY-4.0",
  "themes": [{
    "id": "day",
    "name": "Club colours",
    "light": { "accent": "#0ea5e9" },
    "dark": { "bg": "#05070a", "accent": "#38bdf8", "leader": "#facc15" },
    "fonts": {
      "text": { "family": "Club Sans", "files": [{ "file": "fonts/club-sans.woff2", "weight": "100 900", "style": "normal" }] },
      "numbers": { "family": "JetBrains Mono" },
      "headings": { "family": "Jost" }
    },
    "logo": { "light": "images/logo.svg", "dark": "images/logo-white.svg" },
    "background": { "dark": "images/track.jpg", "fit": "cover" }
  }]
}
```

| Field | What it holds |
|---|---|
| `format` | always `slotpilot.extension` |
| `api` | the version of the format, `1`; a package for a newer version does not load |
| `id` | the package's id: 1 to 40 of `a-z 0-9 -`, not starting with `-`, equal to the folder's name. Not `standard`, `new`, `copy`, `light`, `dark`, the old name of a race view (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `bracket`, `chaos`), nor starting with `slotpilot-` |
| `name` | 1 to 60 characters, the package's name in the list of packages |
| `version` | up to 40 of `A-Z a-z 0-9 . + -`, starting with a letter or digit, e.g. `1.0.0` |
| `author`, `license` | optional texts, up to 100 characters each |
| `description` | an optional text, up to 500 characters |
| `themes` | the themes of the package (below) |
| `layouts`, `certificates`, `plugins` | its layouts ([Layout format](layout-format.md)), certificate designs ([Certificate format](certificate-format.md)) and plugins ([Plugin format](plugin-format.md)) |

A package lists at least one part, in any of the four lists, up to 20 in each. Each part has:

- `id`: 1 to 40 of `a-z 0-9 -`, not starting with `-`, given once in the package, across all its lists. Everywhere else, in the lists of SlotPilot, in links and in the API, the part is known as `<package id>/<part id>`: the theme above is `club-colours/day`.
- `name`: 1 to 60 characters, shown in lists.

Nothing else may stand in the manifest or in a theme. What a theme leaves out comes from the standard look, so the smallest theme is `{ "id": "plain", "name": "Plain" }`.

A theme made or copied with the theme editor goes into a new package or a package made here, its id made from its name (`club-colours/club-colours`); a package you upload can hold as many as you like.

The machine-readable description is the JSON schema [`slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json), with examples beside it.

## Colours

`light` and `dark` set colours for the light and the dark colour scheme, each by the name of a design value. Colours are written in hex only: `#rgb`, `#rrggbb`, or `#rrggbbaa` with transparency (`#000000b3` is black at 70 %).

A theme is chosen per area: the **display** (the race views and what covers them, such as the winner screen) or the **interface** (every other page). The column "Areas" says where a value takes effect: `both` in the display and the interface, `display` only on the race views.

The columns "Light" and "Dark" give the standard look, which applies where a theme sets nothing.

| Value | Areas | Light | Dark | What it colours |
|---|---|---|---|---|
| `bg` | both | `#f1f5f9` | `#0b0f14` | the page background |
| `surface` | both | `#ffffff` | `#121821` | panels, cards and buttons |
| `fg` | both | `#0f172a` | `#f1f5f9` | text |
| `muted` | both | `#475569` | `#94a3b8` | secondary text |
| `faint` | both | `#94a3b8` | `#64748b` | faint text and lines |
| `border` | both | `#cbd5e1` | `#334155` | borders |
| `row-hover` | both | `#eef2f7` | `#1a2230` | a table row under the pointer |
| `backdrop` | both | `#0f172a73` | `#00000099` | the shade behind a dialog |
| `accent` | both | `#2563eb` | `#60a5fa` | chosen items, main buttons, the titles in lists that open an entry |
| `accent-fg` | both | `#ffffff` | `#0b0f14` | text on the accent |
| `link` | both | `#0000ee` | `#9e9eff` | links in running text, visited or not |
| `running-bg` | both | `#dcfce7` | `#14532d` | the badge of a running race |
| `running-fg` | both | `#166534` | `#bbf7d0` | its text |
| `running-dot` | both | `#16a34a` | `#4ade80` | its dot |
| `paused-bg` | both | `#fef3c7` | `#78350f` | the badge of a paused race |
| `paused-fg` | both | `#92400e` | `#fde68a` | its text |
| `fastest` | both | `#9333ea` | `#c084fc` | the fastest lap of all |
| `personal-best` | both | `#16a34a` | `#4ade80` | a driver's best lap |
| `slower` | both | `#dc2626` | `#fca5a5` | a slower lap |
| `highlight` | both | `#b45309` | `#fbbf24` | penalties and urgent pit stops |
| `leader` | both | – | – | position 1 in the race views; without it each view keeps its own colour |
| `false-start` | both | as `button-danger` | as `button-danger` | a false start |
| `button-danger` | both | `#dc2626` | `#dc2626` | buttons that stop or delete |
| `button-danger-fg` | both | `#ffffff` | `#ffffff` | their text |
| `button-warning` | both | `#fbbf24` | `#fbbf24` | buttons that pause |
| `button-warning-fg` | both | `#111827` | `#111827` | their text |
| `fuel-ok` | both | `#16a34a` | `#22c55e` | a full tank |
| `fuel-low` | both | `#d97706` | `#f59e0b` | a low tank |
| `fuel-empty` | both | `#dc2626` | `#ef4444` | an empty tank |
| `fuel-track` | both | `#e2e8f0` | `#1e293b` | the empty part of the fuel bar |
| `background-veil` | display | `#ffffffb3` | `#000000b3` | the veil over the background image, which keeps the view readable |
| `gauge-face` | both | `#f8fafc` | `#0b0d10` | the dial of the sport and chronograph views |
| `gauge-ring` | both | `#cbd5e1` | `#2a2f38` | its rim and hub |
| `gauge-label` | both | `#334155` | `#cbd5e1` | its numbers |
| `gauge-good` | both | `#16a34a` | `#16a34a` | the band of faster laps |
| `gauge-bad` | both | `#dc2626` | `#dc2626` | the band of slower laps |
| `flip-bg` | display | `#1e293b` | `#f1f5f9` | the sport view's flip digits |
| `flip-fg` | display | `#f8fafc` | `#0b0d10` | their digits |
| `flip-shade` | display | `#00000014` | `#00000014` | their darker lower half |

The vintage view keeps its own colours of paper and brass whatever the theme; it takes the theme's fonts and logo. The lane boards keep their greys and their chequered flag in the same way.

## Fonts

`fonts` sets up to three fonts:

| Slot | What it sets | Standard, interface | Standard, display |
|---|---|---|---|
| `text` | the text | the system's font | Inter |
| `numbers` | times, laps and positions, with digits of equal width | JetBrains Mono | JetBrains Mono |
| `headings` | headings and titles | as `text` | as `text` |

Each is a `family`: 1 to 60 letters, digits, spaces, `_` and `-`.

- **Without `files`** it is a font that comes with SlotPilot, or one every browser has: `system-ui`, `sans-serif`, `serif`, `monospace`.
- **With `files`** it is a font of the theme's own: 1 to 16 files of the package, each with an optional `weight` (a number from 1 to 1000, or a range such as `"100 900"` for a variable font) and `style` (`normal` or `italic`).

The fonts that come with SlotPilot:

| Family | Kind |
|---|---|
| Inter | sans-serif, the race views' text |
| JetBrains Mono | monospace, numbers |
| Roboto | sans-serif |
| Roboto Condensed | narrow sans-serif |
| Jost | geometric sans-serif |
| Fraunces | serif |
| Noto Serif Display | serif for large titles |
| Tangerine | script |

### Font licences

All fonts that come with SlotPilot are under the [SIL Open Font License 1.1](https://openfontlicense.org/), which allows using and passing them on; their licence texts are on the **Third-party licences** tab of **About SlotPilot** (see [Finding your way](../introduction.md#finding-your-way)). A theme that names them needs no files and no licence of its own.

A theme with fonts of its own passes those fonts on to everyone it is shared with. Only take fonts whose licence allows that, such as the SIL Open Font License, and put the licence text into the package (e.g. `fonts/OFL.txt`). Many fonts sold for print or bundled with a system may not be passed on.

## Logo and background

- `logo`: the logo per colour scheme, `light` (for light pages, usually dark lettering) and `dark`. It replaces the SlotPilot logo in the head of race control and, when the track profile has no logo, in the race views of its area (the display's `light` logo also on printouts without a logo of their own); **About SlotPilot** and the setup of the first administrator always show SlotPilot's.
- `background`: an image under the race views per colour scheme, with `fit`: `cover` (fills the screen, the default), `contain` (whole image, may leave a margin) or `tile` (repeated). It shows only in the display area, behind the veil `background-veil`, and never in the interface or in the vintage view.

If only one colour scheme has an image, it is shown in both. Images are paths in the package. A background of 1920 × 1080 pixels as WebP or JPEG, well under 1 MiB, loads fast also on a small computer such as a Raspberry Pi; logos may be SVG, which SlotPilot cleans of anything but drawing.

## Checks

SlotPilot checks a package whenever it reads it. A package that breaks a rule is not loaded, with all its parts, and an area that chose one of its themes shows the standard look. The field of a problem names the place in the manifest, such as `themes[0].dark.accent`. The reason is one of those listed for [`extension_invalid`](errors.md#extension_invalid), such as `bad_color` for a colour not in hex or `unknown_value` for a name that is no design value.
