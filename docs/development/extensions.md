# Design values, themes and extension packages

How the UI's look is named so that it can be changed: the design values every page is drawn with, the areas they are defined for, and the fonts shipped with the UI. Themes, which set the public values, and the packages that carry them build on this.

Where it lives:

- `schemas/slotpilot.design-values.json`: the list of design values with their base values;
- `schemas/slotpilot.bundled-fonts.json`: the fonts shipped under `/fonts/`;
- `ui/src/app.css`: the base values themselves, the stylesheet every page loads;
- `ui/src/lib/designValues.ts` and `ui/src/lib/bundledFonts.ts`: both lists for the UI, typed, with a check of each file; their tests hold the lists, `app.css`, the font stylesheets and the font files in step;
- `schemas/slotpilot.extension.v1.schema.json`: the manifest of an extension package, with valid and invalid examples in `schemas/examples/extension.v1.*.json`;
- `crates/slotpilot-store/src/extensions.rs`: the packages in the data folder (checking, listing, import, export, delete, serving their files); `theme.rs` beside it: what a theme sets and the rules of its values.

Both lists are JSON, so that the service can read them too (to check a theme) and the UI imports them (for an editor and for the CSS a theme makes).

## Design values

A design value is a CSS custom property the UI is drawn with: a colour, a font stack, an image or a size. Its name is the property without the leading `--` (`bg` is `--bg`). Components use only these, never fixed colours, so every page works in both colour schemes and with a theme.

Each entry of `slotpilot.design-values.json`:

```json
{ "name": "font-text", "kind": "font", "group": "fonts", "public": true, "areas": ["display", "interface"], "base": { "light": "system-ui, sans-serif", "dark": "system-ui, sans-serif" }, "base_display": { "light": "'Inter', system-ui, sans-serif", "dark": "'Inter', system-ui, sans-serif" } }
```

- `kind`: `color`, `font` (a font stack), `image` (`url()` or `none`) or `size` (the text sizes of the app's pages).
- `group`: one of the file's `groups`, which also give the order an editor shows them in.
- `public`: whether a theme may set it (below).
- `areas`: the areas it is defined in and may be set for (below). Only the background image and its veil are of the display alone.
- `base`: what `app.css` defines, per colour scheme, as written there; `base_display` where the display has another base (the text font, and `font-view`, which follows it there). `null`: no base, the view decides (below).

The file's `api` is the version of the extension interface the public values belong to: a new public value raises it, as a theme that sets it would not work with an older SlotPilot.

The test `designValues.test.ts` reads the root rules of `app.css` and checks for each value, area and colour scheme that `<html>` gets exactly the base of the list, that a value without a base is never defined, and that every custom property `app.css` defines at the root is in the list. So a new value goes into the list and into `app.css` together.

## Public and internal values

Public values, each per colour scheme:

- base: `bg`, `surface`, `fg`, `muted`, `faint`, `border`, `row-hover`, `backdrop`;
- accent: `accent`, `accent-fg`;
- state: `running-bg`, `running-fg`, `running-dot`, `paused-bg`, `paused-fg`;
- times: `fastest` (the best lap), `personal-best`, `slower`, `highlight` (penalties, urgent pit stops), `leader` (the first place; no base);
- signals: `false-start` (base `var(--button-danger)`), `button-danger`, `button-danger-fg`, `button-warning`, `button-warning-fg`;
- fuel: `fuel-ok`, `fuel-low`, `fuel-empty`, `fuel-track`;
- background, in the display only: `background-image` (base `none`) and `background-veil` over it, which keeps the view readable (light `#ffffffb3`, dark `#000000b3`);
- fonts: `font-text`, `font-numbers` (digits of equal width, as `.num`), `font-headings` (base `var(--font-text)`);
- logo: `logo-image` (base `none`, the SlotPilot logo).

Internal values keep what `app.css` has; they may be made public later without changing the format: `on-lane` (text on a lane's colour), `page-bg` (a race view's background, base `var(--bg)`), `shadow` and `shadow-soft`, `font-view` (the race views' font) and `font-mono` (code, ids and addresses), the start lights' `lamp-*`, the sport dials' `gauge-*`, the flip digits' `flip-*` (with `flip-shade`, their darker lower half), the vintage board's `vintage-*` (with `vintage-split` and `vintage-split-light`, the split of its flip cards), `rain-*` and `lightning-*`, the podium's `medal-*`, and the text sizes `text-*`.

Lane colours are no design value: they belong to the track profile.

## The view decides

A value with `base: null` (`leader`) has no base in `app.css`: only a theme sets it. Each place that shows it reads it with the colour it has today as the fallback, `var(--leader, <its colour>)`, so without a theme every view keeps its own look. Where a view has a palette of its own (the vintage board), it does not read the value at all.

## Areas

There are two areas, each with its own base values and later its own theme:

- `display`: the race views and what covers them (slide show, winner screen);
- `interface`: everything else (race control, the admin and public pages, the guests' sign-up, the view chooser).

`<html>` names the area in `data-area` and the colour scheme (light or dark, the type `ColorScheme` in `ui/src/lib/theme.ts`) in `data-theme`. In `app.css`, the interface's base values are under `:root:not([data-area='display'])`, which also holds while a page names no area, and the display's under `:root[data-area='display']`. Where a display value differs per colour scheme, its dark rule adds the scheme in `:where()` (`:root[data-area='display']:where([data-theme='dark'])`), so it is no more specific than the other base rules and a theme's rules (`:root[data-area=…][data-theme=…]`) always win.

### Naming the area

`ui/src/main.ts` calls `prepareDocument(route)` (`ui/src/lib/look.ts`) before any page mounts, so the style of the area and the colour scheme applies from the first frame:

- `areaOf(route)` goes by the kind of page `parseRoute` found, not by a prefix of the path: a race view (`view`) and a preset (`preset`) are the display; everything else is the interface, also the chooser at `/view` and a link to a design that does not exist (which opens the chooser).
- `data-theme` is the link's colour scheme for a race view (`theme=light|dark`), else this browser's (`browserScheme`: the saved choice, else the system's). A preset starts in this browser's until it has loaded.
- The setup of the first administrator, which opens instead of any page while no user exists, is the interface whatever the address: `main.ts` prepares it as race control.

From then on the pages keep `data-theme` current as before: race control (`App.svelte`) with its switch in the side menu, a race view (`ViewPage.svelte`) with its link's scheme or this browser's. A page never changes its area. The tests in `look.test.ts` hold the area of each kind of route and what `prepareDocument` sets.

### Fonts per area

- The interface's text font is `system-ui`, and the page takes it (`font-family: var(--font-text)`).
- The display's is Inter. The page's own font stays `system-ui` there, as the views set theirs through `--font-view`, which follows the display's text font.
- Numbers are JetBrains Mono in both (`.num` reads `--font-numbers`, `.mono` and `code` read `--font-mono`).
- Headings of the interface read `--font-headings`, only where a page names its area as the interface (so the display's headings keep the view's font), and without specificity, so a heading with a font of its own keeps it (the certificates' titles take the sheet's font, `<h4 class="mono">` on the about page the mono font). With no theme the heading font is the text font, so headings look as the text around them.

## Values made of other values

A custom property whose value uses `var()` is worked out on the element that declares it. The base values are declared at the root, so `--page-bg: var(--bg)` and `--false-start: var(--button-danger)` take the root's `--bg` and `--button-danger`, and do not follow an element further down that sets `--bg` or `--button-danger` for itself (as `ResultFrame.svelte` does for the vintage board). Such an element sets the values made of them there as well.

## Fixed colours in the race views

A second test in `designValues.test.ts` finds every hex, `rgb()` and `hsl()` colour in `ui/src/views/` and compares them with a short list of the ones allowed, each with its reason: the sketches of the view chooser's tiles (`DesignPreview.svelte`) and the white core of a lightning bolt and the canvas mask of the rain (`RainOverlay.svelte`). Any other colour in a view is a design value.

## Bundled fonts

`slotpilot.bundled-fonts.json` lists the fonts shipped under `ui/public/fonts/` (all under the SIL Open Font License 1.1), by family:

- `stylesheet`: `/fonts/fonts.css`, linked from `index.html` on every page (Inter and JetBrains Mono), or `/fonts/certificates.css`, linked only by the certificates' print view;
- `files`: each with its address under `/fonts/`, `weight` (`700` or a range, `100 900`), `style` (`normal` or `italic`) and, where the file covers only part of the characters, `unicode_range`.

A theme may name any of these families without files of its own. `bundledFonts.test.ts` checks that the list is exactly what the two stylesheets declare, and that it names every `.woff2` file in `ui/public/fonts/` once.

## Extension packages

A theme travels as an extension package: a folder with a manifest, `extension.json`, and the files it names. The same format will carry the other kinds of packages, so it exists once:

- `theme`: colours, fonts, a logo and a background image; loaded.
- `layout`, `plugin`, `certificate`: recognised and listed, but not loaded by this version ("not supported"); an import refuses them.

The manifest, as `slotpilot.extension.v1.schema.json` describes it:

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "kind": "theme",
  "id": "club-colours",
  "name": "Club colours",
  "version": "1.0.0",
  "author": "The club", "description": "…", "license": "CC-BY-4.0",
  "theme": {
    "light": { "accent": "#0ea5e9" },
    "dark": { "bg": "#05070a", "accent": "#38bdf8", "leader": "#facc15" },
    "fonts": {
      "text": { "family": "Club Sans", "files": [{ "file": "fonts/club-sans.woff2", "weight": "100 900", "style": "normal" }] },
      "numbers": { "family": "JetBrains Mono" },
      "headings": { "family": "Jost" }
    },
    "logo": { "light": "images/logo.svg", "dark": "images/logo-white.svg" },
    "background": { "dark": "images/track.jpg", "fit": "cover" }
  }
}
```

- `api` is the version of the extension interface (`EXTENSION_API`, also the `api` of `slotpilot.design-values.json`): the package format, the public design values and later what views and plugins build on. A package for a newer one is not loaded (`api_too_new`). One for an older one is brought up to date as it is read (`theme::migrate`; at version 1 there is nothing to do). Each new public design value raises it.
- `id`: 1 to 40 of `a-z 0-9 -`, not starting with `-`, and equal to the folder's name (`id_mismatch` otherwise). Packages in the data folder may not take the ids `standard`, `new`, `copy`, `light`, `dark`, the names of the built-in race views (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `bracket`, `chaos`), or any starting with `slotpilot-`, which belongs to the themes built into the program (`RESERVED_IDS`, `BUILTIN_PREFIX`, `reserved_id`).
- `name` (1 to 60 characters, not blank) and `version` (`A-Z a-z 0-9 . + -`, up to 40) are required; `author`, `description` and `license` are free texts.
- `theme`, for the kind `theme`, holds what it sets; what it leaves out comes from the base:
  - `light`, `dark`: colours by public design value of the kind `color` (the list comes from `slotpilot.design-values.json`, never written out in code), only in hex: `#rgb`, `#rrggbb` or `#rrggbbaa`. Hex is safe to put into CSS as it is and covers transparency.
  - `fonts`: by slot (`text`, `numbers`, `headings`, the public font values without `font-`), each a `family` of 1 to 60 letters, digits, spaces, `_` and `-`. With `files` (1 to 16, each a font file of the package with an optional `weight`, a number or range from 1 to 1000, and `style`, `normal` or `italic`) it is a font of the theme's own; without, it must be a bundled family or a generic one (`system-ui`, `sans-serif`, `serif`, `monospace`).
  - `logo` and `background`: an image of the package per colour scheme; if only one is given it holds for both, so a theme with one logo never shows the SlotPilot logo in the other scheme. `background.fit` is `cover` (the default), `contain` or `tile`; the background shows only in the display area.
- Any other key, in the manifest or the theme, is refused (`unknown_value` with the field, e.g. `dark.lamp-red`).

The schema and the parser are kept in step by `crates/slotpilot-store/tests/schema.rs`: every example under `schemas/examples/extension.v1.*.json` (`invalid-*` ones are refused) and a list of variations are judged alike by both, and the schema's list of colours, font slots, bundled families and limits is compared with the code's. The schema describes every kind; only the parser knows that this version loads themes alone.

## The extensions folder

Packages live in `extensions/<id>/` in the data folder, made at the first import. Each listing reads the folder again, so a package copied in by hand appears at once; packages are checked by the same rules wherever they come from (`check_package`, over a `PackageSource`: a folder or files held in memory).

- A package that breaks a rule is listed with its problem, `{reason, detail, file?, field?}` (`Invalid`), and not loaded; it can still be exported and deleted. That covers packages copied in by hand with forbidden files, links or paths against the rules, and those of kinds not supported.
- Folders whose names start with a dot belong to the service and are never listed or backed up: an import unpacks into `.incoming-<random>/`, a replaced package waits in `.old-<id>-<random>/`, a deleted one in `.deleted-<id>-<random>/` until it is removed. `Extensions::remove_left_behind`, meant for the start, removes those older than ten minutes (as for profiles and backups), and first puts a package back whose replacement a crash cut off after the old one was moved aside.
- Plain files at the top of `extensions/` are ignored.

### Rules and limits

| What | Limit |
| --- | --- |
| ZIP archive to import | 20 MiB (`MAX_ARCHIVE_BYTES`) |
| all files, unpacked | 50 MiB (`MAX_UNPACKED_BYTES`), counted as they come out of the archive, not from its headers |
| files | 200 (`MAX_FILES`); an archive with more than 800 entries is refused unread |
| a font | 5 MiB |
| an image | 10 MiB, at most 8192 pixels a side (from its header) |
| a text, the manifest | 1 MiB, 256 KiB |
| a path | 4 parts, 120 characters |

- Paths: parts of `A-Z a-z 0-9 . _ -` separated by `/`, none starting with a dot; nothing absolute, no `..`, no `\` or `:`, no links (`unsafe_path`); no two paths that differ only in case, as Windows would merge them (`duplicate_path`). The ZIP reader's own check (`zip_paths::safe_path`, shared with restoring a backup) runs as well.
- Files a theme may hold: `extension.json` at the top, fonts (`.woff2 .woff .ttf .otf`), images (`.png .jpg .jpeg .webp .svg`) and texts (`LICENSE*`, `.txt`, `.md`), extensions in lower case. Anything else (`.js`, `.html`, `.css`, …) refuses the whole package with the file named (`forbidden_file`), it is never left out silently.
- Each file's first bytes must fit its extension (`type_mismatch`): `wOF2`, `wOFF`, `\0\1\0\0`/`OTTO`/`true` for fonts, `ImageType::detect` for images, UTF-8 for texts. Fonts are not parsed further (the browser checks them itself); raster images are kept as they are, so an export gives back the same bytes.
- SVG images are written again with only their harmless parts (`svg::sanitize`) when imported, and again when served, which covers packages copied in by hand.
- Leftovers of macOS (`__MACOSX/`, `.DS_Store`) are passed over silently; a ZIP of one folder has that folder taken off.
- Every file the theme names must be in the package (`missing_file`) and be a font or an image as its place wants (`wrong_file_kind`).

The reasons, as `Reason::code` gives them: `not_a_zip`, `too_many_entries`, `unpacked_too_large`, `file_too_large`, `image_too_large`, `unsafe_path`, `bad_path`, `duplicate_path`, `forbidden_file`, `type_mismatch`, `no_manifest`, `bad_manifest`, `wrong_format`, `api_too_new`, `kind_unsupported`, `bad_id`, `id_mismatch`, `reserved_id`, `unknown_value`, `bad_color`, `bad_family`, `unknown_family`, `bad_value`, `missing_file`, `wrong_file_kind`, `unreadable`.

### Import, export, delete

- `Extensions::import(archive, replace)` unpacks into `.incoming-<random>/`, reading the manifest first (so a package of an unsupported kind is told so, `ExtensionError::KindUnsupported`, whatever it holds), checks everything, then renames the folder into place. A package with the same id is replaced only with `replace` (`ExtensionError::Exists` otherwise): moved aside to `.old-<id>-<random>/`, the new one moved in, the old one removed; if moving in fails, the old one goes back. A refused import changes nothing.
- `Extensions::export(id)` writes the package's files into a ZIP under one folder named after it, in the order of their paths, without times of their own, so the same package always gives the same archive and imports as it was.
- `Extensions::delete(id)` moves the package aside at once and then removes it.
- `Extensions::package_file(id, path)` gives a font or an image to serve: only of a package without a problem, only for a path by the rules above, only if no part of the way is a link and the file lies inside the package after `canonicalize`; SVG images sanitised. The manifest and texts are never served.

The errors (`ExtensionError`) map to the API's: `Invalid` (with its reason, file and field) to `extension_invalid`, `KindUnsupported` to `extension_kind_unsupported`, `Unknown` to `unknown_extension`, `Exists` to `extension_exists`, `TooLarge` to `too_large`.

### The write lock

Everything that writes to `extensions/` (import, replace, delete, and later creating and changing themes) holds one lock for the whole folder (`extensions::write_lock`), so two writes run one after the other and never mix. Writes are rare, so a lock per package would only add work. The lock is not reentrant: code that holds it must not call another function that takes it. Reading takes no lock: a write moves whole folders by renaming, so a reader sees a package before or after it.
