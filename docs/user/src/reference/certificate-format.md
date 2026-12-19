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

Every field has a `kind` and its place on the page in millimetres from the top left corner: `x` and `y` for its top left corner, `width` and `height`, each a number with at most one decimal (`12.5`). Width and height are at least 1, and the field lies wholly on the page. Instead of `y`, a field may follow another one ([Fields that follow others](#fields-that-follow-others)); `id` gives a field a name to be followed by. `rotate` turns a field about its middle, in degrees clockwise (−180 to 180, at most one decimal; 0 if left out), e.g. a logo stuck on slightly askew; a turned field still takes its room as if it were not turned.

The fields are drawn in their order, so a later one lies over an earlier one.

### Texts

| `kind` | Shows |
|---|---|
| `text` | `text`, a text of the design's own: 1 to 500 characters, line breaks kept, with [placeholders](#placeholders) that fill in the certificate and words in the language of the page |
| `place` | the place, e.g. "1st" |
| `name` | the driver's or the team's name |
| `drivers` | a team's drivers, joined by " · "; empty for a driver alone |
| `car` | the car |
| `run` | what the run was, e.g. the race's name |
| `event` | the event, as set for the certificates |
| `location` | where it was driven |
| `date` | the day |
| `signature` | a line at the top of the field and the caption `text` under it, with placeholders; the signature's caption, e.g. "Race control", if left out (`{signature}`). `line_color` sets the line's colour (the text's colour if left out), `line_width` its thickness in mm (0.3 if left out) |
| `values` | the values of the run that the designs coming with SlotPilot show (such as the laps, the total time and the best lap of a race, the points of a series), each with its label (see [The values](#the-values)) |

How a text looks:

| Key | What it holds |
|---|---|
| `size` | the size in pt, 4 to 400, at most two decimals; required |
| `min_size` | the smallest size in pt, 4 up to `size`; half of `size` if left out |
| `wrap_size` | the size in pt a text is wrapped at when even `min_size` does not fit on one line: from `min_size` up to `size`; `min_size` if left out |
| `font` | `{ "family": …, "weight": …, "style": … }`: a font that comes with SlotPilot, one every browser has (`system-ui`, `sans-serif`, `serif`, `monospace`) or one of `fonts`; `weight` a whole number from 1 to 1000, `style` `normal` or `italic`. Inter, 400, `normal` if left out |
| `color` | in hex; black, `#000000`, if left out |
| `align` | across the field: `left`, `center` (the default) or `right` |
| `valign` | down the field: `top`, `middle` (the default) or `bottom` |
| `line_height` | the height of a line as a share of the size, 0.5 to 3, at most two decimals; 1.15 if left out |
| `letter_spacing` | room added after each letter, in em (a share of the size), −0.5 to 2, at most three decimals; 0 if left out |
| `balance_spacing` | `true` (the default): a centred text with letter spacing gets as much room before its first letter as after its last, so it stands in the middle; `false` leaves the room after the last letter only |
| `uppercase` | `true` shows the text in capitals; `false` if left out |
| `shadow` | a sharp copy of the text behind it: `x` mm to the right and `y` mm down (below zero to the left and up; −10 to 10, at most one decimal, 0 if left out), in `color` (black if left out) |
| `box` | a [box](#boxes) behind the text, as wide and high as the text and its padding, standing in the field as `align` and `valign` say: a pill behind the event, a slanted tag. It grows with the text and shrinks with it; for a values block it lies behind the whole block |

A text stands in its field as `valign` says. When it does not fit, it is made smaller down to `min_size`; if even that is too wide for one line, it is wrapped onto more lines at `wrap_size`. What is still too long runs out of the field; nothing is ever cut off. So plan fields with room for long names.

A place may show its parts differently:

| Key | What it holds |
|---|---|
| `scale_by_digits` | `true`: a place of two digits at 70 % of the size, of three or more at 50 %, so a long place keeps to the room of a short one; `false` if left out |
| `suffix` | how the suffix ("st" of "1st") looks: `scale`, its size as a share of the number's (0.1 to 1, 1 if left out), `color` (the text's if left out) and `gap`, room before it in em of the suffix (0 to 2, 0 if left out). The letter spacing of the field is the number's; the suffix has none |
| `word` | the word "Place" in the language of the page after the number, on its line: `size` in pt (the field's if left out), `color`, `gap` (room before it in mm, 0 to 100) and `letter_spacing` in em; no word if left out |

### Placeholders

A `text` and a signature's caption may hold placeholders in braces:

| Placeholder | Shows |
|---|---|
| `{place}` | the place, e.g. "1st"; `{place\|number}` its number alone, "1" |
| `{name}` | the driver's or the team's name |
| `{drivers}` | a team's drivers, joined by " · "; `{drivers\|comma}` joins them by ", ". Empty for a driver alone |
| `{car}` | the car, empty if it is not known |
| `{run}` | what the run was |
| `{event}`, `{location}`, `{date}` | the event, where and when, as set for the certificates |
| `{location_date}` | where and when in one, "Club track, 13 June 2026", or the one of them there is; `{location_date\|dot}` joins them by " · " |
| `{event_run}` | the event and the run in one, "Summer Cup · Race", or the one of them there is; `{event_run\|slash}` joins them by " / ", `{event_run\|dash}` by " — " |
| `{signature}` | the signature's caption, e.g. "Race control" |
| `{t:word}` | a word in the language of the page: `title` ("Certificate"), `place` ("Place"), `placing`, `date`, `awarded_to` ("is awarded to"), `driven_by`, `cheer` ("Great driving!"), `result`, `slot_car_race`, `where_when` ("Place & date"), `where_when_short` ("Place, date"), `document`, `race`, `driver`, `team`, `entrant` ("Driver" or "Team", as the certificate is for one or the other), `confirmed` |

`{{` and `}}` stand for the braces themselves. A line whose placeholders are all empty is left out, and the lines after it move up: `{name}` over `{drivers}` shows one line for a driver alone. A line with words or plain text only always stays. A placeholder the format does not know, or a brace without its partner, keeps the design from loading (`unknown_placeholder`).

```json
{ "kind": "text", "text": "{t:awarded_to}\n{name}\n{drivers|comma}", "x": 30, "y": 150, "width": 150, "height": 30, "size": 14 }
```

### Fields that follow others

A field with `follows` instead of `y` starts below another field:

| Key | What it holds |
|---|---|
| `follows.field` | the `id` of the field it follows, which must come before it in `fields`; the field just before it if left out |
| `follows.gap` | the room between the two in mm, at most one decimal; 0 if left out. Below zero, the field overlaps the one it follows |

A field that shows nothing takes no room: what follows it moves up to where it would have started, its gap left out too. So a column of lines can leave out a team's drivers for a driver alone, or the car when it is not known, without a gap. A field aligned to the top (`valign: top`) takes only the room its text needs, at most its height: when its text got smaller to fit, or a values block has fewer values, what follows it moves up by the room left free.

```json
[
  { "kind": "name", "x": 30, "y": 160, "width": 150, "height": 19, "size": 54, "valign": "top" },
  { "kind": "drivers", "x": 30, "follows": { "gap": 0.5 }, "width": 150, "height": 6, "size": 12 },
  { "kind": "car", "id": "car", "x": 30, "follows": { "gap": 1 }, "width": 150, "height": 5, "size": 11 },
  { "kind": "values", "x": 30, "follows": { "field": "car", "gap": 6 }, "width": 150, "height": 20, "size": 17 }
]
```

An `id` is 1 to 40 of `a-z 0-9 -`, not starting with `-`, each given once. With every field showing something, a field that follows another must stay on the page.

### The values

A field `values` shows the values with their labels:

| Key | What it holds |
|---|---|
| `layout` | `row` (side by side, each value over its label, the default), `column` (a line each, "label: value") or `table` (a line each, the label on the left, the value on the right) |
| `label_size` | the labels' size in pt; half of `size` if left out |
| `label_color` | the labels' colour; the text's if left out |
| `label_font` | the labels' font, as `font`; the values' font if left out |
| `label_letter_spacing`, `label_uppercase` | the labels' letter spacing in em and capitals, as for a text |
| `label_gap` | in a row, the room between a value and its label in mm; 0.5 if left out |
| `rule_color` | the colour of the block's lines; the labels' colour if left out |
| `rule_width` | lines above and below the block, in mm (at most two decimals); 0, none, if left out |
| `divider_width` | lines between the values, in mm: between the columns of a row, between the lines of a table; 0, none, if left out |
| `padding` | in a row, the room inside the lines above and below; in a table, the room above and below each value; in mm, 0 if left out |
| `label_above` | `true`: in a row, each label above its value instead of below; `false` if left out |
| `cell` | a [box](#boxes) round each value and its label: a tile, a pill, a bubble |
| `cell_gap` | in a row, the room between the values in mm, 0 to 20; 0 if left out |
| `icon_size` | the size of the values' icons in mm, 1 to 50; 8 if left out |
| `per_value` | how single values differ from the others, by their names: `laps`, `time` (the total time), `best` (the best lap), `lane`, `heats`, `points`, `wins`, `rounds`, `pole` and `fastest`. Each may have `color` (of the value), `label_color`, `fill` and `border_color` (of its `cell`), `weight` (its share of a row's width against the others', 0.1 to 10, at most two decimals, 1 if left out) and `icon` (an image of the package above the value in a row). What a value leaves out is the block's |

The values' own look is the field's: `font`, `size`, `color`, `align`, `letter_spacing` and the others.

```json
{ "kind": "values", "x": 14, "y": 202, "width": 182, "height": 19, "size": 17, "align": "left",
  "label_size": 8.5, "label_above": true, "cell_gap": 3,
  "cell": { "border_width": 0.45, "skew": 12, "padding_x": 6, "padding_y": 3 },
  "per_value": { "time": { "weight": 1.4 }, "best": { "fill": "#fff4e0", "border_color": "#f39c12", "icon": "images/bolt.svg" } } }
```

### Images

| `kind` | Shows |
|---|---|
| `logo` | the design's `logo`; without one the logo for printouts, else the track's logo, else nothing |
| `driver_photo` | the driver's photo |
| `car_image` | the car's picture |
| `image` | `file`, an image of the package, e.g. a sponsor's logo |

`fit` says how an image fills its field: `contain` (all of it, as large as fits, the default) or `cover` (the whole field, cut where it sticks out). `align` (`left`, `center`, `right`) and `valign` (`top`, `middle`, `bottom`) say where an image that does not fill its field sits in it; in the middle if left out. `box` gives the image a frame as large as the field ([Boxes](#boxes)): the image sits inside its padding and is cut to its shape (round corners, slanted sides), the border lies over it; its border is black if `border_color` is left out. A photo cut slanted with an outline, or a logo as a sticker on white:

```json
{ "kind": "driver_photo", "x": 92, "y": 111, "width": 33, "height": 46, "fit": "cover", "box": { "border_width": 0.45, "skew": 5 } }
```

### Lines and boxes

| `kind` | Shows |
|---|---|
| `line` | a line along the top of the field, as wide as the field: `color` (black if left out) and `thickness` in mm, 0.05 to 10, at most two decimals (0.3 if left out). The field's height is the room it takes in a column of fields that follow each other |
| `box` | the field filled with `color` (black if left out), with `border_color`, `border_width`, `border_style`, `radius` and `skew` as a [box](#boxes) has them (no padding); its border is black if left out. A frame without a fill takes a colour that cannot be seen, `#00000000` |

### Boxes

A box is drawn behind a text (`box`), round an image (`box`) or round each value (`cell`):

| Key | What it holds |
|---|---|
| `fill` | its colour inside; none if left out, so only its border is drawn |
| `border_color` | the colour of its border; the text's colour if left out (black round an image) |
| `border_width` | its border in mm, 0 to 5, at most two decimals; 0, none, if left out |
| `border_style` | `solid` (the default) or `dashed` |
| `radius` | its round corners in mm, 0 to 150; more than half its height rounds its ends, and a square box with a radius of half its side is a circle |
| `skew` | slants it in degrees, −45 to 45: its top moves to the right and its bottom to the left about its middle, as italic letters lean (below zero the other way). A slanted box reaches a little past its text or field on either side |
| `padding_x`, `padding_y` | the room between the box and what it holds across and down, in mm, 0 to 20 |

```json
{ "kind": "event", "x": 24, "y": 50, "width": 162, "height": 10, "size": 12.5, "valign": "top",
  "box": { "fill": "#eef5ff", "border_color": "#3a8ee6", "border_width": 0.5, "radius": 10, "padding_x": 6.5, "padding_y": 2 } }
```

## Fonts

The fonts that come with SlotPilot are listed under [Theme format](theme-format.md#fonts); a design may name any of them without files. `fonts` adds up to 8 families of the design's own, each a `family` (1 to 60 letters, digits, spaces, `_` and `-`, each named once) with its `files`: 1 to 16 font files of the package, each with an optional `weight` (a number from 1 to 1000, or a range such as `"400 700"` for a variable font) and `style` (`normal` or `italic`). A family of the design's own may have the name of one that comes with SlotPilot; the design's own is used then.

A design with fonts of its own passes those fonts on to everyone it is shared with: as for themes, take only fonts whose licence allows that, and put the licence text into the package ([Font licences](theme-format.md#font-licences)).

## Checks

SlotPilot checks a package whenever it reads it. A package that breaks a rule is not loaded, with all its parts; an upload is refused, and a package copied in by hand is listed with its problem. The reason is one of those listed for [`extension_invalid`](errors.md#extension_invalid), with the value where it was found, named as in the manifest, e.g. `certificates[0].fields[3].x`:

- `unknown_value`: a key the format does not know, in the design or in a field, also one of another kind of field (such as `fit` on a text);
- `bad_value`: a page, kind, alignment, fit, layout or border style not of the lists above; a number out of its range or with more decimals than it may have; a field past the edge of the page; `min_size` over `size`, `wrap_size` outside `min_size` to `size`; a `text` empty or too long; a field with both `y` and `follows`, one that follows a field not before it or runs off the page, an `id` given twice; too many fields or fonts, a font without files or named twice;
- `unknown_placeholder`: a placeholder in braces the format does not know, such as `{nmae}` or `{t:titel}`, or a brace without its partner;
- `bad_id`: a field's `id`, or the `field` it follows, not of `a-z 0-9 -`;
- `bad_color`: a colour not in hex; `bad_family`: a font's name with other characters; `unknown_family`: a field's font that neither comes with SlotPilot nor is one of `fonts`;
- `unknown_value` also for a value's name in `per_value` that is not one of the list above;
- `missing_file`: a file the design names (also a value's `icon`) that is not in the package; `wrong_file_kind`: a font where an image belongs, or the other way round; `type_mismatch`: a file whose content does not fit its extension;
- `reserved_id`: an id that belongs to SlotPilot, such as `classic`.
