# Certificate format

A certificate design is a part of an extension package: a folder with a manifest, `extension.json`, and the images and fonts it names; one package may hold several designs, and themes, layouts and plugins beside them. It describes one A4 page, upright or across, with a background and fields placed on it: texts such as the place, the name and the values of the run, and images such as the logo or a driver's photo. This page describes what the manifest may hold, so that you can write a design by hand or check one you were given.

A design is put on an installation the same way as a theme: uploaded as a ZIP file on the **Extensions** page, or its folder copied into `extensions` in the data folder (see [Certificate designs](../operations/certificate-designs.md)).

## The folder

```text
club-frame/
├── extension.json
├── LICENSE.txt
├── fonts/
│   └── club-serif.woff2
└── images/
    ├── frame.svg
    ├── club.svg
    └── sponsor.png
```

- The folder's name is the package's `id`.
- Besides `extension.json` a package may hold fonts (`.woff2`, `.woff`, `.ttf`, `.otf`), images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.svg`) and texts (`LICENSE…`, `.txt`, `.md`), with extensions in lower case; code only if it holds a plugin. Any other file, such as `.js`, `.html` or `.css` in a package without a plugin, keeps the whole package from loading.
- Names of files and folders use only `A-Z a-z 0-9 . _ -` and do not start with a dot; a path has at most 4 parts and 120 characters.
- A font may have at most 5 MiB, an image 10 MiB and 8192 pixels a side, a text 1 MiB; all files together 50 MiB, at most 200 of them.

These are the same rules as for a theme ([Theme format](theme-format.md#the-folder)).

## The manifest

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "id": "club-frame",
  "name": "Club frame",
  "version": "1.0.0",
  "author": "The club",
  "license": "CC-BY-4.0",
  "certificates": [{
    "id": "frame",
    "name": "Club frame",
    "page": "landscape",
    "paper": "#fffdf5",
    "background": { "file": "images/frame.svg" },
    "logo": "images/club.svg",
    "fonts": [
      { "family": "Club Serif", "files": [{ "file": "fonts/club-serif.woff2", "weight": "400 700", "style": "normal" }] }
    ],
    "fields": [
      { "kind": "text", "text": "Certificate", "x": 20, "y": 18, "width": 257, "height": 24,
        "font": { "family": "Club Serif", "weight": 700 }, "size": 44, "min_size": 28, "color": "#1f2937" },
      { "kind": "place", "x": 118.5, "y": 52, "width": 60, "height": 28, "size": 60 },
      { "kind": "name", "x": 30, "y": 85, "width": 237, "height": 20, "size": 36, "min_size": 18 },
      { "kind": "values", "x": 40, "y": 122, "width": 217, "height": 22, "size": 16, "label_size": 9, "label_color": "#6b7280" },
      { "kind": "signature", "x": 190, "y": 175, "width": 80, "height": 14, "size": 10, "line_color": "#1f2937" },
      { "kind": "logo", "x": 20, "y": 172, "width": 40, "height": 30 },
      { "kind": "image", "file": "images/sponsor.png", "x": 120, "y": 172, "width": 50, "height": 25 }
    ]
  }]
}
```

| Field | What it holds |
|---|---|
| `format`, `api`, `id`, `name`, `version`, `author`, `license`, `description` | the package, as for every package ([Theme format](theme-format.md#the-manifest)) |
| `certificates` | the certificate designs of the package, each with its `id` (given once in the package) and `name` beside the design (below) |
| `themes`, `layouts`, `plugins` | other parts of the package, if any |

A design is known as `<package id>/<design id>`, the one above as `club-frame/frame`: so it is chosen for certificates and named in the API. It never meets the name of a design that comes with SlotPilot (`classic`, …). A design made with the editor is a package of its own with that one design, its id `certificate` (`club-frame/certificate`).

Nothing else may stand in the manifest, in a design or in a field.

The machine-readable description is the JSON schema [`slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json), with examples beside it (`extension.v1.certificate.json` has every kind of field).

## The page

| Key | What it holds |
|---|---|
| `page` | `portrait` (210 × 297 mm, upright) or `landscape` (297 × 210 mm, across); required |
| `paper` | the colour of the paper under the background, in hex (`#rgb`, `#rrggbb` or `#rrggbbaa`); white, `#ffffff`, if left out |
| `background` | `{ "file": … }`, an image of the package that covers the whole page; optional |
| `logo` | the design's own logo, an image of the package; optional (see the field `logo`) |
| `fonts` | fonts of the design's own (below); optional |
| `fields` | up to 60 fields, drawn in their order, so a later one lies over an earlier one; required |

A background as SVG stays sharp at any size and is small. A photo is best as WebP or JPEG: an A4 page across at 300 dpi is 3508 × 2480 pixels, and large images print slowly on small printers. SVG images are cleaned of anything but drawing.

## Fields

Every field has a `kind` and its place on the page in millimetres from the top left corner: `x`, `y`, `width` and `height`, each a number with at most one decimal (`12.5`). Width and height are at least 1, and the field lies wholly on the page.

### Texts

| `kind` | Shows |
|---|---|
| `text` | `text`, a text of the design's own: 1 to 500 characters, line breaks kept. It is printed as written, whatever the language of the page |
| `place` | the place, e.g. "1st" |
| `name` | the driver's or the team's name |
| `drivers` | a team's drivers, joined by " · "; empty for a driver alone |
| `car` | the car |
| `run` | what the run was, e.g. the race's name |
| `event` | the event, as set for the certificates |
| `location` | where it was driven |
| `date` | the day |
| `signature` | a line at the top of the field and the caption under it, e.g. "Race control"; `line_color` sets the line's colour (the text's colour if left out) |
| `values` | the values of the run that the designs coming with SlotPilot show (such as the laps, the total time and the best lap of a race, the points of a series), each with its label; `layout` is `row` (side by side, each value over its label, the default) or `column` (a line each, "label: value"), `label_size` the labels' size in pt (half of `size` if left out) and `label_color` their colour (the text's colour if left out) |

How a text looks:

| Key | What it holds |
|---|---|
| `size` | the size in pt, 4 to 200, at most one decimal; required |
| `min_size` | the smallest size in pt, 4 up to `size`; half of `size` if left out |
| `font` | `{ "family": …, "weight": …, "style": … }`: a font that comes with SlotPilot, one every browser has (`system-ui`, `sans-serif`, `serif`, `monospace`) or one of `fonts`; `weight` a whole number from 1 to 1000, `style` `normal` or `italic`. Inter, 400, `normal` if left out |
| `color` | in hex; black, `#000000`, if left out |
| `align` | `left`, `center` (the default) or `right` |

A text stands in the middle of its field, from top to bottom. When it does not fit, it is made smaller down to `min_size`, then wrapped onto more lines. What is still too long runs out of the field at the bottom; nothing is ever cut off. So plan fields with room for long names.

A field keeps its place even when it has nothing to show, such as `drivers` for a driver alone or a driver without a photo: the space stays empty.

### Images

| `kind` | Shows |
|---|---|
| `logo` | the design's `logo`; without one the logo for printouts, else the track's logo, else nothing |
| `driver_photo` | the driver's photo |
| `car_image` | the car's picture |
| `image` | `file`, an image of the package, e.g. a sponsor's logo |

`fit` says how an image fills its field: `contain` (all of it, as large as fits, the default) or `cover` (the whole field, cut where it sticks out).

## Fonts

The fonts that come with SlotPilot are listed under [Theme format](theme-format.md#fonts); a design may name any of them without files. `fonts` adds up to 8 families of the design's own, each a `family` (1 to 60 letters, digits, spaces, `_` and `-`, each named once) with its `files`: 1 to 16 font files of the package, each with an optional `weight` (a number from 1 to 1000, or a range such as `"400 700"` for a variable font) and `style` (`normal` or `italic`). A family of the design's own may have the name of one that comes with SlotPilot; the design's own is used then.

A design with fonts of its own passes those fonts on to everyone it is shared with: as for themes, take only fonts whose licence allows that, and put the licence text into the package ([Font licences](theme-format.md#font-licences)).

## Checks

SlotPilot checks a package whenever it reads it. A package that breaks a rule is not loaded, with all its parts; an upload is refused, and a package copied in by hand is listed with its problem. The reason is one of those listed for [`extension_invalid`](errors.md#extension_invalid), with the value where it was found, named as in the manifest, e.g. `certificates[0].fields[3].x`:

- `unknown_value`: a key the format does not know, in the design or in a field, also one of another kind of field (such as `fit` on a text);
- `bad_value`: a page, kind, alignment, fit or layout not of the lists above; a number out of its range or with more than one decimal; a field past the edge of the page; `min_size` over `size`; a `text` empty or too long; too many fields or fonts, a font without files or named twice;
- `bad_color`: a colour not in hex; `bad_family`: a font's name with other characters; `unknown_family`: a field's font that neither comes with SlotPilot nor is one of `fonts`;
- `missing_file`: a file the design names that is not in the package; `wrong_file_kind`: a font where an image belongs, or the other way round; `type_mismatch`: a file whose content does not fit its extension;
- `reserved_id`: an id that belongs to SlotPilot, such as `classic`.
