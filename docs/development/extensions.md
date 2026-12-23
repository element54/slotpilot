# Design values, themes and extension packages

How the UI's look is named so that it can be changed, and how themes change it: the design values every page is drawn with, the extension packages that carry themes, the store and the HTTP APIs that keep and serve them, the theme chosen per area, applying a theme in the browser, and previews. The extensions page and its editors (themes, layouts, certificate designs) are in [ui.md](ui.md#extensions-page).

## Overview

- **Design values** are the named colours, fonts and images of the UI, with base values per colour scheme and per area (display or interface). A theme sets the public ones.
- **Extension packages** carry themes, layouts of race views, certificate designs and plugins, any mix of them, each a part of the package with an id of its own: a folder with a manifest and its files. The store checks every package in `extensions/` of the data folder, beside the three themes built into the program.
- **The service** keeps the theme chosen for each area, tells pages when the look changes (a revision in the status), and serves themes; administrators make and change themes, layouts and certificate designs through it.
- **The browser** turns a theme into CSS before a page's first frame, and switches it live.
- **Previews** show real pages in a frame with a theme, also one not saved yet; the extensions page, the theme editor and the layout editor use them.

Where it lives:

- `schemas/slotpilot.design-values.json`: the list of design values with their base values;
- `schemas/slotpilot.bundled-fonts.json`: the fonts shipped under `/fonts/`;
- `ui/src/app.css`: the base values themselves, the stylesheet every page loads;
- `ui/src/lib/designValues.ts` and `ui/src/lib/bundledFonts.ts`: both lists for the UI, typed, with a check of each file; their tests hold the lists, `app.css`, the font stylesheets and the font files in step;
- `schemas/slotpilot.extension.v1.schema.json`: the manifest of an extension package, with valid and invalid examples in `schemas/examples/extension.v1.*.json`;
- `crates/slotpilot-store/src/extensions/`: the packages in the data folder, a file per topic, the tests of them all in `extensions/tests.rs`:
  - `mod.rs`: the limits of a package, the reserved ids and `BUILTIN_PREFIX`;
  - `manifest.rs`: the manifest (`Manifest`, `Kind`, `Header`) and the ids of packages and parts;
  - `files.rs`: the files a package may hold (`FileKind`, `kind_of`, `file_kind_in`) and the rules of their paths;
  - `check.rs`: where a package's files come from (`PackageSource`) and the check of a package (`check_package`, `CheckedPackage`);
  - `listing.rs`: `Extensions` and the packages as listed, the list of themes, the list of layouts, the list of certificate designs and that of plugins;
  - `install.rs`: import, upload, export and delete, the hidden folders they use and unpacking an archive;
  - `approvals.rs`: approving a package's plugins, what a replaced package keeps of it, and switching parts off and on;
  - `serve.rs`: serving the files of a package; `builtin.rs`: exporting the built-in themes and the standard;
  - `error.rs`: `Reason`, `Invalid` and `ExtensionError`; `lock.rs`: the write lock;
- beside it, the formats and their rules: `theme.rs` (what a theme sets), `layout_file.rs`, `certificate_file.rs`, `plugin_file.rs` ([plugins.md](plugins.md)) and `form.rs` (forms a package describes);
- the editors' code: `extensions/edit.rs` (themes, and the helpers the others share), `extensions/edit_layout.rs` (layouts) and `extensions/edit_certificate.rs` (certificate designs);
- `crates/slotpilot-store/src/extension_state.rs`: what is kept of the packages in the database: whether each layout and plugin is on, whether a package's plugins are approved, whether an editor made it;
- `crates/slotpilot-store/src/settings.rs`: the theme chosen per area (`Appearance`);
- `builtin/extensions/<id>/`: the themes built into the program, which `crates/slotpilot-store/src/builtin_themes.rs` carries inside it;
- `crates/slotpilot-server/src/extension_api.rs`, `theme_api.rs`, `layout_api.rs`, `certificate_api.rs`, `views_api.rs` and `preview_api.rs`: the HTTP APIs of packages, themes, layouts, certificate designs, the views of displays and previews (plugins: `plugin_api.rs`, [plugins.md](plugins.md)); `sample.rs`: the sample race; `app/settings.rs`: the choice per area, the revision of the look and that of the views;
- `ui/src/lib/look.ts`: the area of each page;
- `ui/src/lib/appearance/`: applying a theme in the browser: the CSS generator, the mirror of the service's rules, the look each page shows;
- `ui/src/Logo.svelte`: the logo of the page's area;
- `ui/src/lib/preview.ts`, `ui/src/PreviewFrame.svelte`, `ui/src/lib/views/preview.ts` and `ui/src/DesignSamplePage.svelte`: previews of pages in a frame;
- `ui/src/ExtensionsPage.svelte`, `InstalledTab.svelte`, `ThemesTab.svelte`, `CertificatesTab.svelte`, `LayoutsTab.svelte`, `PluginsTab.svelte` with `PluginApproval.svelte`, `ui/src/lib/extensions.ts`, `lib/installed.ts` and `lib/themesTab.ts`: the extensions page with its packages and tabs ([ui.md](ui.md#extensions-page));
- `ui/src/ThemeEditor.svelte`, `lib/themeEditor.ts` and `lib/contrast.ts`: the theme editor;
- `ui/src/PackageDialog.svelte` with `lib/packageChoice.ts` and `lib/packageFiles.ts`: where a new part goes, and the paths of its files.

The design values and the bundled fonts are JSON, so that the service can read them too (to check a theme) and the UI imports them (for the editor and for the CSS a theme makes).

Sections:

- [Design values](#design-values): public and internal values, the view decides, areas, values made of other values, fixed colours, bundled fonts.
- [Extension packages](#extension-packages): the manifest and its parts, the ids of parts, the manifest's fields, the extensions folder, rules and limits, import and export, the write lock, the HTTP API, own packages and parts to copy, what the database keeps of a package (on and off).
- [Built-in themes](#built-in-themes) and how to add one.
- [Themes in the service](#themes-in-the-service): the theme of each area, the status and the revision, the theme API, making and changing themes.
- [Layouts](#layouts): the format of a layout, a part of a package, its variants, grid and blocks, limits and checks, the starter layout, the layouts in the store, making and changing them, the layouts in the service (the API, what displays read and the revision of the views).
- [Certificate designs](#certificate-designs): the format of a certificate design, a part of a package, its fields, limits and checks, the designs in the store, making and changing them, the designs in the service, drawing one, the built-in designs as field designs.
- Plugins, the parts of the kind `plugin`, have a file of their own: [plugins.md](plugins.md).
- [Applying a theme](#applying-a-theme) in the browser: the CSS, no flicker, the live switch, a view's own theme, the logo.
- [Previews](#previews): the preview frame, race views as previews, the sample page, the messages.

## Design values

A design value is a CSS custom property the UI is drawn with: a colour, a font stack, an image or a size. Its name is the property without the leading `--` (`bg` is `--bg`). Components use only these, never fixed colours, so every page works in both colour schemes and with a theme (the few exceptions are listed in [Fixed colours in the race views](#fixed-colours-in-the-race-views); the certificates keep their paper colours).

Each entry of `slotpilot.design-values.json`:

```json
{ "name": "font-text", "kind": "font", "group": "fonts", "public": true, "areas": ["display", "interface"], "base": { "light": "system-ui, sans-serif", "dark": "system-ui, sans-serif" }, "base_display": { "light": "'Inter', system-ui, sans-serif", "dark": "'Inter', system-ui, sans-serif" } }
```

- `kind`: `color`, `font` (a font stack), `image` (`url()` or `none`) or `size` (the text sizes of the app's pages).
- `group`: one of the file's `groups`, which also give the order an editor shows them in.
- `public`: whether a theme may set it (below).
- `areas`: the areas it is defined in and may be set for (below). Only the background image with its veil and the sport view's flip digits are of the display alone.
- `base`: what `app.css` defines, per colour scheme, as written there; `base_display` where the display has another base (the text font, and `font-view`, which follows it there). `null`: no base, the view decides (below).

The file's `api` is the version of the extension interface the public values belong to ([The manifest's fields](#the-manifests-fields)); a theme that sets a new public value would not work with an older SlotPilot.

The test `designValues.test.ts` reads the root rules of `app.css` and checks for each value, area and colour scheme that `<html>` gets exactly the base of the list, that a value without a base is never defined, and that every custom property `app.css` defines at the root is in the list. So a new value goes into the list and into `app.css` together.

### Public and internal values

Public values, each per colour scheme:

- base: `bg`, `surface`, `fg`, `muted`, `faint`, `border`, `row-hover`, `backdrop`;
- accent: `accent`, `accent-fg`, `link` (links in running text; base the browser's colour of an unvisited link, light `#0000ee`, dark `#9e9eff`. `app.css` gives it to every link, visited or not, with `:where(a:link, a:visited)`, which weighs nothing, as the browser's own colour of links does: a link that a rule colours itself, such as `a.button` or the titles of a list, keeps that colour);
- state: `running-bg`, `running-fg`, `running-dot`, `paused-bg`, `paused-fg`;
- times: `fastest` (the best lap), `personal-best`, `slower`, `highlight` (penalties, urgent pit stops), `leader` (the first place; no base);
- signals: `false-start` (base `var(--button-danger)`), `button-danger`, `button-danger-fg`, `button-warning`, `button-warning-fg`;
- fuel: `fuel-ok`, `fuel-low`, `fuel-empty`, `fuel-track`;
- background, in the display only: `background-image` (base `none`) and `background-veil` over it, which keeps the view readable (light `#ffffffb3`, dark `#000000b3`);
- fonts: `font-text`, `font-numbers` (digits of equal width, as `.num`), `font-headings` (base `var(--font-text)`);
- logo: `logo-image` (base `none`, the SlotPilot logo);
- gauge, the dials of the sport and chrono views and their sketch on the view chooser's tile: `gauge-face` (the dial), `gauge-ring` (its rim, the hub, the fuel gauge's track and the line under the lap count), `gauge-label` (the chrono view's numbers, the fuel gauge's ticks), `gauge-good` and `gauge-bad` (the bands for faster and slower laps, the fuel gauge's reserve);
- flip, in the display only: the sport view's flip digits of the lap count, `flip-bg`, `flip-fg` and `flip-shade` (their darker lower half, base `rgb(0 0 0 / 8%)`).

None of the gauge and flip values is made of another, and none is made of them, so a theme that sets them at the root reaches every place that reads them ([Values made of other values](#values-made-of-other-values)).

Internal values keep what `app.css` has; they may be made public later without changing the format: `on-lane` (text on a lane's colour), `page-bg` (a race view's background, base `var(--bg)`), `shadow` and `shadow-soft`, `font-view` (the race views' font) and `font-mono` (code, ids and addresses), the start lights' `lamp-*`, the vintage board's `vintage-*` (with `vintage-split` and `vintage-split-light`, the split of its flip cards), the lane boards' `boards-*`, `rain-*` and `lightning-*`, the podium's `medal-*`, and the text sizes `text-*`.

Lane colours are no design value: they belong to the track profile.

### The view decides

A value with `base: null` (`leader`) has no base in `app.css`: only a theme sets it. Each place that shows it reads it with the colour it has today as the fallback, `var(--leader, <its colour>)`, so without a theme every view keeps its own look. Where a view has a palette of its own (the vintage board, the lane boards), it does not read the value at all.

### Areas

There are two areas, each with its own base values and its own theme:

- `display`: the race views and what covers them (slide show, winner screen);
- `interface`: everything else (race control, the admin and public pages, the guests' sign-up, the view chooser).

`<html>` names the area in `data-area` and the colour scheme (light or dark, the type `ColorScheme` in `ui/src/lib/theme.ts`) in `data-theme`. In `app.css`, the interface's base values are under `:root:not([data-area='display'])`, which also holds while a page names no area, and the display's under `:root[data-area='display']`. Where a display value differs per colour scheme, its dark rule adds the scheme in `:where()` (`:root[data-area='display']:where([data-theme='dark'])`), so it is no more specific than the other base rules and a theme's rules (`:root[data-area=…][data-theme=…]`) always win.

#### Naming the area

`ui/src/main.ts` calls `prepareDocument(route)` (`ui/src/lib/look.ts`) before any page mounts, so the style of the area and the colour scheme applies from the first frame:

- `areaOf(route)` goes by the kind of page `parseRoute` found, not by a prefix of the path: a race view (`view`) and a preset (`preset`) are the display; everything else is the interface, also the chooser at `/view` and a link to a design that does not exist (which opens the chooser).
- `data-theme` is the link's colour scheme for a race view or the interface's sample page (`mode=light|dark`), else this browser's (`browserScheme`: the saved choice, else the system's). A preset starts in this browser's until it has loaded.
- The setup of the first administrator, which opens instead of any page while no user exists, is the interface whatever the address: `main.ts` prepares it as race control.

From then on the pages keep `data-theme` current as before: race control (`App.svelte`) with its switch in the side menu, a race view (`ViewPage.svelte`) with its link's scheme or this browser's. A page never changes its area. The tests in `look.test.ts` hold the area of each kind of route and what `prepareDocument` sets.

#### Fonts per area

- The interface's text font is `system-ui`, and the page takes it (`font-family: var(--font-text)`).
- The display's is Inter. The page's own font stays `system-ui` there, as the views set theirs through `--font-view`, which follows the display's text font.
- Numbers are JetBrains Mono in both (`.num` reads `--font-numbers`, `.mono` and `code` read `--font-mono`; in the display `.mono` reads `--font-numbers`, as there it holds times, laps and positions).
- Headings of the interface read `--font-headings`, only where a page names its area as the interface (so the display's headings keep the view's font), and without specificity, so a heading with a font of its own keeps it (the certificates' titles take the sheet's font, `<h4 class="mono">` on the about page the mono font). With no theme the heading font is the text font, so headings look as the text around them.
- The race views name their titles themselves (below).

#### What the race views read

Every race view and every screen that covers one (`ui/src/views/*View.svelte`, `ResultFrame.svelte` with the winner, heat, slide show, evening and bracket screens on it, `ChaosView.svelte`) reads:

- `--font-view` for its text (it follows `--font-text` in the display);
- `--font-numbers` for times, laps and positions, through `.mono` (and the phone's speeds);
- `--font-headings` for its titles: the session's title in the view's head (`.view-head .session` in `app.css`, the tower's, the phone's and the vintage board's), the result screens' heading and the headings of their lists and cards;
- `--page-bg` for the background of its root, and `.view-message` (what a view shows in place of the race) as well. Under a background image a theme makes it transparent. The vintage board (its root `.vintage-view` in `views/layoutRoots.css`, and `.screen.vintage` in `ResultFrame.svelte`) sets `--page-bg` to its paper for itself, and the lane boards (`.boards-view`) to their chequered flag, so they show no background image. The chaos button's arm screen (`ArmScreen.svelte`) lies over everything and keeps `--bg`, so that nothing below shows through.
- `--leader` for position 1, as `var(--leader, <its colour>)`:

| View | Position 1 without a theme |
|---|---|
| TV, sport | `var(--lane-color)` |
| phone | `var(--lane-color, var(--fg))` |
| cockpit, columns | `var(--lane-color, var(--accent))` |
| chronograph | `var(--muted)` |
| tower | `var(--fg)` (the row's text) |
| vintage, lane boards | their own palette; do not read `--leader` |

A position is the leader's only while the view ranks the drivers (`class:leader`). The winner screen's large `P1` (`WinnerScreen.svelte`, `.hero-position`) reads `var(--leader, var(--lane-color, var(--fg)))`, in the winner's lane without a theme; on the vintage board `.screen.vintage` sets `--digit-fg` to its flip digit's colour, which goes first.

### Values made of other values

A custom property whose value uses `var()` is worked out on the element that declares it. The base values are declared at the root, so `--page-bg: var(--bg)` and `--false-start: var(--button-danger)` take the root's `--bg` and `--button-danger`, and do not follow an element further down that sets `--bg` or `--button-danger` for itself (as `ResultFrame.svelte` does for the vintage board). Such an element sets the values made of them there as well.

### Fixed colours in the race views

A second test in `designValues.test.ts` finds every hex, `rgb()` and `hsl()` colour in `ui/src/views/` and compares them with a short list of the ones allowed, each with its reason: the sketches of the view chooser's tiles (`DesignPreview.svelte`) and the white core of a lightning bolt and the canvas mask of the rain (`RainOverlay.svelte`). Any other colour in a view is a design value.

Four more tests there hold what the views read:

- the root of every race view and covering screen (the class of the element its markup opens with) has `background: var(--page-bg)` and no `var(--bg)`, the arm screen excepted;
- every rule in a view that sets `--bg` for itself also sets `--page-bg`, and the vintage board's root sets `--page-bg: var(--vintage-bg)`;
- `--leader` stands only as `var(--leader, <fallback>)`, in each view that ranks the drivers (for the TV big screen in its lane cards, `blocks/LaneCards.svelte`) and on the winner screen, and never in the vintage board;
- no rule at the root of a race view or covering screen makes a custom property of `var(--lane-color)`, which is set per lane further down and would be worked out at the root without it.

### Bundled fonts

`slotpilot.bundled-fonts.json` lists the fonts shipped under `ui/public/fonts/` (all under the SIL Open Font License 1.1), by family:

- `stylesheet`: `/fonts/fonts.css`, linked from `index.html` on every page (Inter and JetBrains Mono), or `/fonts/certificates.css`, linked only by the certificates' print view;
- `files`: each with its address under `/fonts/`, `weight` (`700` or a range, `100 900`), `style` (`normal` or `italic`) and, where the file covers only part of the characters, `unicode_range`.

A theme may name any of these families without files of its own. `bundledFonts.test.ts` checks that the list is exactly what the two stylesheets declare, and that it names every `.woff2` file in `ui/public/fonts/` once.

## Extension packages

A theme travels as an extension package: a folder with a manifest, `extension.json`, and the files it names. The same format carries every kind of extension, so it exists once, and one package may hold any mix of them, its **parts** (`Part`), each kind in a list of its own (`Kind::list`):

- `themes`: colours, fonts, a logo and a background image each;
- `layouts`: race views of one's own, blocks placed on a grid ([Layouts](#layouts));
- `certificates`: certificate designs, one A4 page with fields placed on it each ([Certificate designs](#certificate-designs));
- `plugins`: race views and blocks of their own in JavaScript, and settings ([plugins.md](plugins.md)); their code runs only once the package's plugins are approved ([On and off](#on-and-off)).

A package lists at least one part (else `bad_manifest` without a field). The rules of the parts:

- **Id.** Each part has an `id` of the form of a package's id, given once in the package across all lists (`bad_id` at `layouts[1].id`).
- **Name.** Each part has a `name` of 1 to 60 characters, not blank (`bad_manifest` at `themes[0].name`).
- **Values.** Beside them stand the values of its kind, read by the reader of its kind (`ThemeFile::from_value`, `LayoutFile::from_value`, `CertificateFile::from_value`, `PluginFile::from_value`) once the id and name are taken off.
- **Count.** A list holds at most 20 parts (`MAX_PARTS`, `bad_value` at the list).
- **How refusals are named.** What a reader refuses is named as in the manifest: the reader's field goes below the part's place (`manifest_field`: a theme's `dark.accent` is `themes[0].dark.accent`, a layout's `layout.variants.wide` `layouts[1].variants.wide`). `reader_field` is the way back, for the editors, which name a part's fields as its reader does.
- **Unknown keys.** A key of the manifest that is a list of objects of no kind this version knows is `kind_unsupported` with the list as `field` (`ExtensionError::KindUnsupported` on import), so a package of a later version says why; any other key it does not know is `unknown_value`, `kind` too.
- **What the code reads.** `Manifest::files()` lists the files the parts name (`FileUse`), each with its field in the manifest, a plugin's modules among them; `Manifest::parts()` the parts with their kind, id and name.

The manifest, as `slotpilot.extension.v1.schema.json` describes it:

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "id": "club",
  "name": "Club pack",
  "version": "1.0.0",
  "author": "The club", "description": "…", "license": "CC-BY-4.0",
  "themes": [{
    "id": "colours",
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
  }],
  "layouts": [{ "id": "tv", "name": "Club TV", "variants": { "wide": { "columns": 12, "rows": 12, "blocks": [] } } }],
  "certificates": [{ "id": "frame", "name": "Club frame", "page": "landscape", "fields": [] }]
}
```

### The ids of parts

Outside its manifest a part is known as `<package id>/<part id>` (`part_id`, `split_part_id`, `is_part_id`): the theme above is `club/colours`, the layout `club/tv`. Every list, lookup and API names parts so:

- the themes and their choice per area;
- the layouts and the race views of the directory (`/view/club/tv`);
- the certificate designs and the design chosen for certificates;
- the plugins, their views (`club/board`, `club/board.split`) and blocks (`club/board.laps`);
- what the database keeps of a part.

The themes built into the program keep their short ids (`standard`, `slotpilot-neon`): each is a package of one theme, known by the package's id. The race views and certificate designs built into the UI are no packages and keep theirs (`slotpilot-tv`, `classic`). A part's id never meets one of those, as it has a `/`.

A package's id alone (a theme chosen, a certificate design chosen, a link or preset of a layout) names nothing else and falls back as a missing one does: the standard theme, the classic design, the view chooser.

### The manifest's fields

The fields of the manifest, and the values of a theme:

- `api` is the version of the extension interface (`EXTENSION_API`, also the `api` of `slotpilot.design-values.json`): the package format, the public design values and the view interface (`VIEW_API`, which a race view reads as `view.api`; [views.md](views.md#the-version)).
  - A package for a newer one is not loaded (`api_too_new`). One for an older one is brought up to date as it is read (`theme::migrate`, `layout_file::migrate`, `certificate_file::migrate`, `plugin_file::migrate`; at version 1 there is nothing to do).
  - A plugin is the exception: code is never brought up to date, so a plugin loads only for this version (`api_mismatch`, told before `api_too_new`).
  - Additions to the interface do not raise the version, only breaking changes do; a plugin names the additions it needs as `features` ([plugins.md](plugins.md#versions-and-features)). Once a version with themes is released, each new public design value raises it.
- `id`: 1 to 40 of `a-z 0-9 -`, not starting with `-`, and equal to the folder's name (`id_mismatch` otherwise).
  - Packages in the data folder may not take a reserved id (`RESERVED_IDS`, `BUILTIN_PREFIX`, `is_reserved_id`; refused as `reserved_id`): `standard`, `new`, `copy`, `light`, `dark`; the old names of the built-in race views (`tv`, `tower`, `cockpit`, `columns`, `phone`, `sport`, `chrono`, `vintage`, `bracket`, `chaos`), which links and presets still take as aliases of their ids ([views.md](views.md#ids-and-aliases)); or any starting with `slotpilot-`, which belongs to the themes and race views built into the program ([Built-in themes](#built-in-themes)).
  - The names of the certificate designs built into the UI (`classic`, …) are free: a design of a package is known as `<package>/<part>`, so the chosen design is never ambiguous.
- `format` must be `slotpilot.extension` (`wrong_format`).
- `name` (1 to 60 characters, not blank) and `version` (`A-Z a-z 0-9 . + -`, up to 40, starting with a letter or digit) are required. `author` and `license` (up to 100 characters, `MAX_AUTHOR_CHARS`) and `description` (up to 500, `MAX_DESCRIPTION_CHARS`) are optional texts.
- A theme (an entry of `themes`) holds what it sets beside its `id` and `name`; what it leaves out comes from the base:
  - `light`, `dark`: colours by public design value of the kind `color` (the list comes from `slotpilot.design-values.json`, never written out in code), only in hex: `#rgb`, `#rrggbb` or `#rrggbbaa`. Hex is safe to put into CSS as it is and covers transparency.
  - `fonts`: by slot (`text`, `numbers`, `headings`, the public font values without `font-`), each a `family` of 1 to 60 letters, digits, spaces, `_` and `-`. With `files` (1 to 16, each a font file of the package with an optional `weight`, a number or range from 1 to 1000, and `style`, `normal` or `italic`) it is a font of the theme's own; without, it must be a bundled family or a generic one (`system-ui`, `sans-serif`, `serif`, `monospace`).
  - `logo` and `background`: an image of the package per colour scheme; if only one is given it holds for both, so a theme with one logo never shows the SlotPilot logo in the other scheme. `background.fit` is `cover` (the default), `contain` or `tile`; the background shows only in the display area.
- Any other key, in the manifest or a theme, is refused (`unknown_value` with the field, e.g. `themes[0].dark.lamp-red`).

The schema and the parser are kept in step by `crates/slotpilot-store/tests/schema.rs`: every example under `schemas/examples/extension.v1.*.json` (`invalid-*` ones are refused) and a list of variations are judged alike by both, and the schema's list of colours, font slots, bundled families and limits is compared with the code's.

The schema describes every kind; of a plugin it describes what this version loads, and refuses what a later version runs as the parser does ([plugins.md](plugins.md#the-schema)). What the schema cannot say of a layout or a certificate design is listed under their limits and checks ([layouts](#limits-and-checks-of-a-layout), [certificate designs](#limits-and-checks-of-a-certificate-design)).

### The extensions folder

Packages live in `extensions/<id>/` in the data folder, made at the first import. Each listing reads the folder again, so a package copied in by hand appears at once; packages are checked by the same rules wherever they come from (`check_package`, over a `PackageSource`: a folder or files held in memory).

Checking a package reads all its files (the manifest parsed, every file's first bytes, the size of every image), so `Extensions` keeps the result of each with the package's stamp and uses it again while the stamp is the same:

- **The stamp** is every entry below the folder, links not followed, with its kind, size and the time it was last changed, read without reading a file. On Windows each entry's own metadata is asked for, since what a folder's listing says of an entry is a copy the file system updates later.
- **What it sees.** Any file added, removed, renamed or written changes the stamp, so a package changed by hand is checked again at the next look. Only a file written again with the same size within the same instant of the file system's clock would go unseen.
- **Who uses it.** `list`, `get`, `read` (so `themes` and `certificate_designs`) and `package_file` go through it. A package deeper or larger than any package may be is checked every time (it has a problem anyway).
- **One for the service.** Clones of an `Extensions` share what was checked, so the service holds one (`App::extensions`) and every handler uses it.
- **Writes.** Every write through it (import, delete, making and changing a theme) forgets the package it changes when it is done and counts the write. A reader that checked the package while it was written does not keep what it read, whatever its stamp, so a change of the same size within the same instant is seen too. `list` forgets packages gone.

- A package that breaks a rule is listed with its problem, `{reason, detail, file?, field?}` (`Invalid`), and not loaded; it can still be exported and deleted. That covers packages copied in by hand with forbidden files, links or paths against the rules, and those of kinds not supported.
- Folders whose names start with a dot belong to the service and are never listed or backed up: an import unpacks into `.incoming-<random>/`, a replaced package waits in `.old-<id>-<random>/`, a deleted one in `.deleted-<id>-<random>/` until it is removed. `Extensions::remove_left_behind`, meant for the start, removes those older than ten minutes (as for profiles and backups), and first puts a package back whose replacement a crash cut off after the old one was moved aside. A replace writes the file `.replacing-<id>`, naming the old folder, before it moves the old package aside, and removes it once the replace is over, whether the old folder could be removed or the old package went back; only a folder such a marker names is put back, and only while no package of its id is there. An `.old-…` folder without a marker (one that could not be removed in full) is never put back, so a package deleted since does not come back.
- Plain files at the top of `extensions/` are ignored.

### Rules and limits

| What | Limit |
|---|---|
| ZIP archive to import | 20 MiB (`MAX_ARCHIVE_BYTES`) |
| all files, unpacked | 50 MiB (`MAX_UNPACKED_BYTES`), counted as they come out of the archive, not from its headers |
| files | 200 (`MAX_FILES`); an archive with more than 800 entries is refused unread |
| a font | 5 MiB |
| an image | 10 MiB, at most 8192 pixels a side (from its header) |
| a text, the manifest | 1 MiB, 256 KiB |
| a plugin's script or stylesheet, sound, data | 2 MiB (`MAX_CODE_BYTES`), 2 MiB (`MAX_SOUND_BYTES`), 1 MiB (`MAX_DATA_BYTES`) |
| a path | 4 parts, 120 characters |

- Paths: parts of `A-Z a-z 0-9 . _ -` separated by `/`, none starting with a dot and none a name Windows takes for a device (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`, also with an extension, such as `com3.png`; `is_windows_device`, shared with the profiles' file names); nothing absolute, no `..`, no `\` or `:`, no links (`unsafe_path`); no two paths that differ only in case, as Windows would merge them (`duplicate_path`). The ZIP reader's own check (`zip_paths::safe_path`, shared with restoring a backup) runs as well.
- Files a package may hold, by what it holds (`file_kind_in(code, path)`), extensions in lower case:
  - every package (`kind_of(path)`): `extension.json` at the top, fonts (`.woff2 .woff .ttf .otf`), images (`.png .jpg .jpeg .webp .svg`) and texts (`LICENSE*`, `.txt`, `.md`);
  - a package that holds a plugin (`Manifest::has_plugins`) also, anywhere in it: scripts (`.js .mjs`), stylesheets (`.css`), sounds (`.ogg .mp3 .wav`) and data (`.json`) (`FileKind::Script`, `Style`, `Sound`, `Data`);
  - anything else (`.html`, a `.js` in a package without a plugin, …) refuses the whole package with the file named (`forbidden_file`); it is never left out silently.

  What the package holds comes from the manifest, which is read first, both by `check_package` and by an import. The limits are those of the table, whatever the package holds.
- Each file's first bytes must fit its extension (`type_mismatch`): `wOF2`, `wOFF`, `\0\1\0\0`/`OTTO`/`true` for fonts, `ImageType::detect` for images, `AudioType::detect` (as for winner melodies) for sounds, UTF-8 for texts, scripts and stylesheets, JSON for data. Fonts are not parsed further (the browser checks them itself); raster images are kept as they are, so an export gives back the same bytes.
- SVG images are written again with only their harmless parts (`svg::sanitize`) when imported, and again when served, which covers packages copied in by hand.
- Leftovers of macOS (`__MACOSX/`, `.DS_Store`) are passed over silently; a ZIP of one folder has that folder taken off.
- Every file a part names (`Manifest::files()`) must be in the package (`missing_file`, with the field in the manifest, `themes[0].logo.light`) and be a font, an image or a module as its place wants (`wrong_file_kind`, told as the manifest is read, by the file's extension; its content must fit that extension, `type_mismatch`). Parts may name the same file.
- **The checksum.** `CheckedPackage::checksum` is the SHA-256 (64 hex digits) over every file of the package in the order of their paths, each as its path, a zero byte, the SHA-256 of its content in hex and a line break (`package_checksum`).

  It is worked out with the check, for every package, so the same files give the same checksum wherever the package comes from (folder, archive, program), and any change to a file, a name or the set of files changes it. The code of a package's plugins is told apart by it ([plugins.md](plugins.md#the-checksum)).

The reasons, as `Reason::code` gives them: `not_a_zip`, `too_many_entries`, `unpacked_too_large`, `file_too_large`, `image_too_large`, `unsafe_path`, `bad_path`, `duplicate_path`, `forbidden_file`, `type_mismatch`, `no_manifest`, `bad_manifest`, `wrong_format`, `api_too_new`, `kind_unsupported`, `api_mismatch`, `feature_missing`, `bad_id`, `id_mismatch`, `reserved_id`, `unknown_value`, `bad_color`, `bad_family`, `unknown_family`, `bad_value`, `unknown_placeholder`, `missing_file`, `wrong_file_kind`, `unreadable`.

### Import, export, delete

- `Extensions::import(&db, archive, replace)` unpacks into `.incoming-<random>/`, reading the manifest first (so a package with parts of a kind not supported is told so, `ExtensionError::KindUnsupported`, whatever it holds), checks everything, then renames the folder into place. Each file unpacked is synced to the disk (`atomic_file::write_synced`), then every folder of the hidden one (`sync_tree`), and the folder `extensions/` before a package replaced is removed, so that a power cut never leaves a package with empty files where the old one was.

  A package with the same id is replaced only with `replace` (`ExtensionError::Exists` otherwise): moved aside to `.old-<id>-<random>/`, the new one moved in, the old one removed once the database keeps what follows from the upload (`own`, the approval); if moving in fails, the old one goes back. If the database step fails, the new package is taken out again (`Extensions::take_out`) and the old one, if any, goes back. A refused import changes nothing. A package replaced keeps what the database keeps of it and its parts, but is no longer one of the editors' own (`PackageState::own`, [Own packages](#own-packages-and-parts-to-copy)): its parts came from outside.
- `Extensions::export(id)` writes the package's files into a ZIP under one folder named after it, in the order of their paths, without times of their own, so the same package always gives the same archive and imports as it was. `Extensions::export_name(id)` is the id it is exported under.
- The standard is no package, but `export("standard")` gives a template as `my-theme` ("My theme"): its manifest only, made afresh from `slotpilot.design-values.json` (`theme::standard_theme`), so it is never out of date. It imports without a problem.
  - **Colours.** It sets every public colour with a base in both colour schemes, written in hex (`rgb(0 0 0 / 60%)` becomes `#00000099` by `theme::hex_color`, `var(--button-danger)` is followed to its value); `leader`, which has no base (the views decide), is left out.
  - **Fonts.** It sets only those whose base names the same bundled or generic family first in both areas: `numbers` (JetBrains Mono). `text` differs per area (system-ui in the interface, Inter in the display) and `headings` follows it, so both are left out.
- `Extensions::delete(id, &db)` deletes the package with all its parts: it moves the package aside at once and then removes it, and removes what the database keeps of it and of its parts ([On and off](#on-and-off)) in the same step: the rows go in a database transaction that is undone if the package cannot be moved aside. The standard and the built-in themes are refused (`ExtensionError::Builtin`). Export and delete go by the package; a single part of a package of the editors' own is removed with `remove_part` ([Own packages](#own-packages-and-parts-to-copy)).
- `CheckedPackage::files` has each file's kind, size and `hash`: the start of the SHA-256 of its content (16 hex digits; the whole of it goes into the package's checksum), worked out when the package is checked and kept with it, so it changes with the content. The theme API puts it into the address of the file as `?v=`.
- `Extensions::list()` gives each package (`Package`) with what its manifest says (name, version, author, description, api) and its parts (`PartHeader {kind, id, name}`): those of the checked manifest, or of one with a problem as far as it can be read leniently (`Header::peek`: each list's entries with an id of the right form), so a package with a problem still shows what it holds.
- `Extensions::theme(id)` is the theme as `Extensions::themes()` has it (the standard, a built-in one by its id, or a theme of a package in the data folder by `<package>/<part>`, with its package's problem), `None` if there is no such theme. `ThemeEntry` has the part's `id`, its `package` and `part`, and `theme()` the checked theme.
- `Extensions::layouts()`, `certificate_designs()` and `plugins()` list the parts of their kind of every package in the data folder, sorted by id, each a `PartEntry` (`id`, `package`, `part`, `kind`, the part's `name`, its package's `version` and `problem`, and the checked package; `layout()`, `design()`, `page()`, `plugin()` and `checksum()` give what is checked); `layout(id)`, `certificate_design(id)` and `plugin(id)` find one by its `<package>/<part>` (`part_of(id, kind)` underneath), `None` for anything else.
- `Extensions::package_file(id, path)` gives a font or an image to serve (never a plugin's script, stylesheet, sound or data: `servable`): only of a package without a problem, only for a path by the rules above, only if no part of the way is a link and the file lies inside the package after `canonicalize`; SVG images sanitised. The manifest and texts are never served.

`read`, `export` and `package_file` take a built-in theme from the program (below); `list` and `get` know only the data folder.

The errors (`ExtensionError`) map to the API's: `Invalid` (with its reason, file and field) to `extension_invalid`, `KindUnsupported` to `extension_kind_unsupported`, `Unknown` to `unknown_extension`, `Exists` to `extension_exists`, `Builtin` to `builtin_theme`, `Unusable` (a theme with a problem, which can be neither changed nor copied) to `theme_unusable`, `NotSwitchable` to `extension_not_switchable`, `ReadOnly` (a part of an uploaded package, to be copied rather than changed) to `extension_read_only`, `TooLarge` to `too_large`, `UnknownPackage` to `unknown_extension`, `LastPart` to `extension_last_part`, `UnknownFile` to `not_found`; `Io` and `Db` (the file system or the database failed) are internal errors.

The theme, layout and certificate design APIs map them their own way (below): `Invalid` to `theme_invalid`, `Unknown` to `unknown_theme`, and so on.

### The write lock

Everything that writes to `extensions/` through `Extensions` (import, replace, delete, making and changing themes, layouts and certificate designs, switching a part off and on, approving a package's plugins, and removing what was left behind) holds one lock for the whole folder (`extensions::write_lock`, a `WriteGuard`), so two writes run one after the other and never mix. Writes are rare, so a lock per package would only add work. The lock is not reentrant: code that holds it must not call another function that takes it.

Restoring a backup swaps the whole folder without this lock (`StagedRestore::apply` in `backup.rs`). It runs only in setup, under `App::backup_lock`.

Reading takes no lock, so a reader may meet a package while it is written: a replaced package moved aside for a moment, a file removed between listing the package's files and reading them. Such a package looks as if it had a problem.

So a look that finds a problem takes the write lock (waiting for the write under way) and looks once more (`Extensions::inspect`); only then is the problem reported. The thread that holds the lock looks once (the guard marks it), so a writer never waits for itself. A package with a real problem costs that second look, which its stamp answers from what was checked.

Writers rename files and folders while readers may have them open: a changed file is written under a hidden name and renamed over the old one (`AtomicFile::commit`), and packages are moved in, aside and away by renaming their folders. All of these go through `atomic_file::rename`. On Linux and macOS a reader never stops a rename. On Windows the standard library's rename replaces a file that readers opened as Rust opens files (allowing it to be deleted), which tempfile's own `persist` cannot; a folder with a file open inside, or the name of a file just removed that a reader still holds, cannot be taken until the reader closes it, so `rename` tries again for up to two seconds while Windows answers "access is denied".

### The HTTP API

`extension_api.rs` serves the packages under `/api/extensions` (all `experimental`):

| Endpoint | Role | What it does |
|---|---|---|
| `GET /api/extensions` | administrator | `{api, extensions: [Extension]}`, each `{id, name, version, author, description, api, size_bytes, parts: [{id, kind, name}], counts: {themes, layouts, certificates, plugins}, own, plugins_approved, problem?: {code, detail, file?, field?}}`: the data folder only, sorted by id, without hidden folders and built-in themes; `parts` by their ids `<package>/<part>` in the order of the manifest's lists (of a package with a problem those whose id can be read); what a package with a problem does not say readably is `null`, its `problem.code` is the `Reason` |
| `POST /api/extensions[?replace=true]` | administrator | the body is the ZIP archive (`application/zip`); 201 with the package as listed and, if a replace withdrew its plugins' approval, `approval_withdrawn: {new_plugins, more_rights}` (`UploadedExtension`, [Approval on replace](#approval-on-replace)) |
| `GET /api/extensions/{id}/export.zip` | administrator | `Extensions::export`, named `<export_name>.zip`; also a built-in theme and `standard` |
| `DELETE /api/extensions/{id}` | administrator | 204; the package with all its parts; a built-in theme or `standard` is `builtin_theme` |
| `DELETE /api/extensions/{id}/parts/{part}[?delete_package=true]` | administrator | `{package_deleted}` (`RemovedPart`): `Extensions::remove_part` ([Own packages](#own-packages-and-parts-to-copy)); `extension_read_only`, `extension_last_part`, `theme_unusable`, `builtin_theme` (409), `unknown_extension` (404) |
| `PUT /api/extensions/{id}/parts/{part}/enabled` | administrator | `{enabled}` (`ExtensionEnabled`), answered as sent: `Extensions::set_enabled` of the part `<id>/<part>` ([On and off](#on-and-off)); `NotSwitchable` (a theme or a certificate design) is `extension_not_switchable` (409), `Unknown` `unknown_extension` |
| `PUT /api/extensions/{id}/approval` | administrator | `{approved}` (`ExtensionApproval`), answered as sent: `Extensions::set_plugins_approved`; a package without plugins is `extension_not_switchable` (409) |
| `GET /api/extensions/{id}/files/{*path}` | none | a font or an image (`Extensions::package_file`) |
| `GET /api/extensions/{id}/v/{checksum}/{*path}` | none | a file of a package one of whose plugins runs, by the checksum of its files (`Extensions::plugin_file`, [plugins.md](plugins.md#serving-a-plugins-files)) |

- The writing endpoints come only from the service's own pages or with a token (`same_origin_only`). An upload checks the login before it reads the body, then refuses one whose `Content-Length` is over `MAX_ARCHIVE_BYTES` (20 MiB) unread, and counts the rest while it comes (`too_large` either way), as restoring a backup does.
- `ExtensionError` maps to the codes as above; `Invalid` gives `extension_invalid` with `reason` (`Reason::code`), `detail`, `file` and `field` (the UI's texts per reason: `problemText` and `extensionErrorText`, [ui.md](ui.md#extensions-page)).
- The files are public and in `PUBLIC_READS` (`cors.rs`), so pages of other sites may read them. Its `matches()` takes a last `{*…}` for the rest of the path, one or more parts, none empty; the pattern is the path exactly as utoipa writes it into the specification, `/api/extensions/{id}/files/{*path}` (and `/api/extensions/{id}/v/{checksum}/{*path}`).
- Each file's answer has the type of the file's content (checked against its extension), `X-Content-Type-Options: nosniff` and `Cache-Control: public, max-age=86400`. The addresses a theme gives carry `?v=<version>`, which the endpoint ignores. An SVG image is sanitised on the way out and gets the policy of photos (`SVG_POLICY`).
- A package with a problem serves nothing. A path against the rules (`..`, also percent-encoded, which axum decodes before the store sees it), a link on the way or a file outside the package after `canonicalize` is `not_found`.
- The service calls `Extensions::remove_left_behind()` at the start (`main.rs`), logging what it put back or removed.
- There is one `Extensions` for the whole service: `App` makes it on the data folder and lends it out (`App::extensions`), so the extension API, the theme API, the certificate design API and the status share what was checked. `ExtensionState` holds the `App`.
- **What each write calls.** An upload calls `App::themes_changed` and a delete `App::package_deleted(id)` (below), removing a part `App::part_removed` (or `App::package_deleted` with the last part); all of these, and switching a part or approving a package's plugins, call `App::views_changed` too ([Layouts in the service](#layouts-in-the-service)), whatever the package holds.
- **The logs of plugins.** Uploading a package, approving its plugins and switching a plugin write a line into the log of each plugin concerned; deleting a package forgets its plugins' logs, removing a plugin its own ([plugins.md](plugins.md#the-log-of-a-plugin)).

**The addresses of parts.** A part is addressed by two parts of the path, its package's id and its own: `/api/themes/{package}/{part}`, `/api/layouts/{package}/{part}`, `/api/certificate-designs/{package}/{part}`, `/api/plugins/{package}/{part}`, each with what goes below (`/files/…`, `/settings`, `/log`), and `/api/extensions/{id}/parts/{part}/enabled`. Never an id with an encoded `/`, which proxies treat in different ways. The themes built into the program have one part, their id: `GET /api/themes/{package}` serves the standard and those alone. In bodies and answers a part's id is `<package>/<part>` as a whole. The UI builds the addresses with `partPath(id)` of `ui/src/lib/api/extensions.ts`.

`Api` (`ui/src/lib/api/client.ts`) has `extensions()`, `uploadExtension(file, replace)`, `deleteExtension(id)`, `removeExtensionPart(partId, deletePackage)`, `setExtensionEnabled(partId, enabled)` and `setExtensionApproval(id, approved)`; `ui/src/lib/api/extensions.ts` has `extensionExportUrl(id)` and `partPath(id)`, with the types `Extension`, `UploadedExtension` (with `ApprovalWithdrawn`), `ExtensionPart`, `ExtensionEnabled`, `ExtensionApproval`, `PackageTarget` and `RemovedPart`; an `ApiError` keeps the problem's `reason`, `file` and `field` in `details`.

### Own packages and parts to copy

The editors of the service (themes, layouts, certificate designs) put each part they make into a package of their own, a new one or one they made before, and change only parts of such packages: a part of an uploaded package can be read, chosen, switched and copied, never changed in place, so an update of a club's package never meets changes made to it here.

- **How "own" is known.** In the database, not in the package: the package's row of `extension_state` (kind `package`) has `own` in its `data` (`PackageState::own`), set by `add_package` when an editor makes a package (`Database::set_package_own`), taken back when an upload replaces the package. A package copied in by hand, or restored with a backup that lacks the row, is no one's own. A manifest cannot claim it.
- **Where a part goes** (`PackageTarget`, in the bodies of `POST /api/themes`, `/api/layouts` and `/api/certificate-designs` as `package`: `{"name": …}` or `{"id": …}`, not both, `bad_request`; left out, a new package named as the part). Both go through `add_part`. The UI asks for it in a dialog (`choosePackage`, `PackageDialog.svelte`; [ui.md](ui.md#extensions-page)).
  - `PackageTarget::New(name)`: a new package with that name (`package.name` is refused as a name is), its id from the name (`free_id`: `-2`, `-3`, … where taken, never reserved), version `1.0.0`.
  - `PackageTarget::Existing(id)`: a package of the editors' own (`own_package`); one not there, a built-in theme or a reserved id is `ExtensionError::UnknownPackage` (`unknown_extension`), an uploaded one `ReadOnly` (`extension_read_only`), one with a problem `Unusable`. Its name, version, author, description and licence stay.
- **The part's id** comes from its own name as a package's does (`id_from_name_or`, the kind's word if nothing is left), told apart from the package's other parts by `-2`, `-3`, … (`free_part_id`): "Club colours" in a new package "Club colours" is `club-colours/club-colours`, a second one there `club-colours/club-colours-2`. Renaming a part never renames its package, nor changes its id.
- **Files a part brings** (a copy's) that clash with the package's, in any case, get the first free `-2`, `-3`, … name (`numbered_path`: `images/logo-2.svg`, `LICENSE-2`), and the part's values name them so (`with_paths`, which rewrites every text equal to a renamed path, then reads the part again); a text (licence) that is there with the same bytes is not taken twice. So no two parts of an own package share a file a copy brought.
- **A part's files are its own.** Putting or deleting a file another part of the package names is refused as `duplicate_path` with that part's field (`refuse_named_by_others`); `change_package` never removes a file a part still names. The details of a layout and of a certificate design give the paths the other parts name as `other_files` (`Manifest::files_of_others`), so an editor chooses other paths.
- **Removing a part.** `Extensions::remove_part(&db, id, with_package)` takes a part out of a package of the editors' own with the files only it names and forgets its row of `extension_state` (`forget_part_state`).
  - The last part goes only with the whole package (`with_package`, then as `delete`), else `ExtensionError::LastPart` (`extension_last_part`). An uploaded package's part is `ReadOnly`, an unknown one `Unknown`, one of a package with a problem `Unusable`, a built-in theme `Builtin`. It answers `Removed::Part(kind)` or `Removed::Package(kind)`.
  - `DELETE /api/extensions/{id}/parts/{part}[?delete_package=true]` serves it (`{package_deleted}`, [The HTTP API](#the-http-api)); an area whose theme was the part gets the standard (`App::part_removed`), and the revisions of the look and of the views change. What else names the part (the certificate design chosen, a preset's view) finds it no more, as any unknown id.
- **Changing.** `own_part(db, id, kind)` finds the part and refuses one of a package that is not own (`ExtensionError::ReadOnly`, `extension_read_only`); every change of a theme, a layout or a certificate design and every file put or taken out goes through it. Refusals of the package's check are named as the part's reader names them (`for_editor`, `reader_field`), as the editors' bodies do.
- **Copying.** Any part without a problem can be copied (`part_to_copy`), also one of an uploaded package, into a new package or one of the editors' own: the copy has the part's values, the files the part names and the package's texts (a licence), not the other parts' files; a new package also gets its package's author, description and licence.
- The lists of themes, layouts and certificate designs, and their details, say `own`; the UI offers editing only for those and copying for the others.

### On and off

What the service keeps of the packages beside their files is in the database, in the table `extension_state` (`crates/slotpilot-store/src/extension_state.rs`): `id` (primary key), `kind`, `enabled` (0 or 1) and `data` (a JSON object, `{}` until used), a row each:

- **of a part**, by its id `<package>/<part>` and its kind: whether it is on, and what else its kind keeps in `data` (a plugin its settings under `settings`, [plugins.md](plugins.md#settings)). A layout or a plugin can be switched off and on; a theme or a certificate design cannot (`Kind::is_switchable`).
- **of a package**, by its id, of the kind `package` (`PackageState`): `enabled` whether its plugins are approved, `data.approved_plugins` the plugins approved with the rights each asked for then (`ApprovedPlugins`, `{"<part>": {"role", "http"}}`, [Approval on replace](#approval-on-replace)), `data.own` whether an editor made it ([Own packages](#own-packages-and-parts-to-copy)).

- **No row** means a part is on and a package neither approved nor own. A plugin runs only while it is on **and** approved: its package's plugins are approved and it is one of the plugins approved (`ExtensionStates::plugin_approved`, `plugin_runs`, `Database::plugin_runs`; an approval without a readable `approved_plugins` approves none); a new package's plugins are on but not approved, so none runs until an administrator approves them, all at once, and each can then be switched off on its own. Most parts never get a row.
- `Extensions::set_enabled(&db, id, enabled)` writes the row of the part `<package>/<part>` of a package in the data folder, also of one with a problem as far as its manifest can be read, under the write lock, and answers its kind. A part of a kind that cannot be switched is `ExtensionError::NotSwitchable`; no such part `ExtensionError::Unknown`. Switching keeps the row's `data`; a row written for another kind is replaced, its `data` with it.
- `Extensions::set_plugins_approved(&db, id, approved)` writes the package's row, under the write lock, with the rights of its plugins as its manifest names them (`plugin_rights`), and answers its plugins' ids; taking the approval back forgets them. A package without plugins is `ExtensionError::NotSwitchable`, none `ExtensionError::Unknown`. `Database::set_package_own` keeps whether an editor made it; both keep the other values of the row.
- `Database::put_extension_data(id, kind, key, value)` keeps one value of a part's row's `data` by its key, the rest of `data` and `enabled` as they are; a part without a row gets one, on, a row of another kind is replaced. Whether the part is there and what its kind keeps is the caller's affair.
- `Database::extension_states()` reads every row at once (`ExtensionStates`: `get(id)`, `of(id, kind)`, `is_enabled(id, kind)`, `data_of(id, kind, key)`, `package(id)`, `plugin_approved(id)`, `plugin_runs(id)`), for a list; `Database::extension_state(id)`, `extension_enabled(id, kind)`, `package_state(id)` and `plugin_runs(id)` read one. A part's row belongs to it by id **and** kind: one of another kind has no effect on it. A row of a kind this version does not know is passed over.
- **The rows are removed only when their package is deleted** through the service (`Extensions::delete`: the package's row and those of `<id>/…`), or a part's row with its part (`remove_part`). Never by themselves, at the start or when a listing misses the package: a folder that cannot be read for a moment, or a package taken out by hand, must not lose what was kept of it.

  A row without its part has no effect while there is none, and holds again once a part of its id and kind is back. Replacing a package by an import keeps its rows, but takes back `own`, and the approval if the new version asks for more ([Approval on replace](#approval-on-replace)). An upload of a package whose id was not there (one taken out by hand) takes back `own` and an approval kept of the one before too: another package of the same id was never approved.
- The rows are in the database, so every backup holds them and a restore brings them back with the packages of its `extensions/` ([operations.md](operations.md#what-a-backup-holds)).
- Over the API, administrators switch a part with `PUT /api/extensions/{id}/parts/{part}/enabled` and approve a package's plugins with `PUT /api/extensions/{id}/approval` ([The HTTP API](#the-http-api)); the layouts and plugins say whether each is on (`enabled`), the plugins whether their package's are approved (`approved`), and displays are given only the layouts that are on and the plugins that run. **Set up a display** offers the layouts that are on under **Own layouts** ([views.md](views.md#entries-of-packages)).

### Approval on replace

`Extensions::upload` (which `import` wraps) answers `Uploaded {package, approval}`. For a package replaced whose plugins were approved, it compares the rights the new manifest asks for (`plugin_rights`: per plugin `PluginRights {role, http}`, read leniently by `PluginRights::peek`) with those approved (`Database::approved_plugins`) in `Withdrawn::between`: a plugin id not approved is new, a higher `role` (read < race control < admin) or an HTTP target not approved is more (`PluginRights::beyond`). Nothing new or more: `ApprovalOnReplace::Kept`, the approval and what was approved stay (fewer plugins or rights change nothing, so a plugin left out and brought back is not new). Else `ApprovalOnReplace::Withdrawn`, and the approval is taken back in the same transaction that takes back `own`. The API writes the outcome into each plugin's log ([plugins.md](plugins.md#the-log-of-a-plugin)). In this version a loaded plugin can only ask for `read` and no HTTP targets, so only a new plugin withdraws it; the comparison is ready for the rights of later versions.

## Built-in themes

Besides the standard, three themes come with the program, each a package like one in the data folder:

| id | Name | Look |
|---|---|---|
| `slotpilot-neon` | Neon | near-black blue with glowing cyan and magenta, a grid of light and light trails |
| `slotpilot-scanner` | Scanner | deep black with a red scanner light, amber LED accents, chrome greys and condensed type |
| `slotpilot-masters-of-the-circuit` | Masters of the Circuit | a dusky violet night with gold and orange glow, a rock fortress shaped like a skull, serif headings |

Each sets every public colour in both colour schemes (the gauges and flip digits too), takes only bundled fonts, and has a logo (SVG) and a background (WebP, 1920 × 1080) per colour scheme, with the licence of the repository.

- **Where they live.** In the repository under `builtin/extensions/<id>/`; a file at the top of `builtin/extensions/`, such as its `README.md`, belongs to no theme and is skipped. `crates/slotpilot-store/src/builtin_themes.rs` carries that folder inside the program with `rust-embed`: a release build embeds the files (the store's `build.rs` rebuilds it when the folder changes), a debug build reads them from the folder. They are read once, when first needed, and never written to the data folder, so they are not in a backup either.
- **Checked like every package.** Each folder is a package checked by `check_package` with its reserved id allowed, and its id must start with `slotpilot-` (`bad_id` otherwise); it holds one theme and nothing else (`bad_manifest` otherwise; the theme's id within it is `theme`). The theme is known by the package's id (`slotpilot-neon`), not as `<package>/<part>`. A built-in theme with a problem would be listed with it and not loaded; the tests make sure none has one.
- **The list of themes.** `Extensions::themes()` gives the standard first (`standard`, no package, `checked` empty), then the built-in themes, then the themes of the packages in the data folder (`<package>/<part>`) with their packages' problems, each marked `builtin` or not. Packages without a theme, those whose manifest cannot be read and one copied in by hand under the id of a built-in theme have none there; `Extensions::list()` (the data folder) still has them.
- **Chosen, copied and exported, never changed or deleted.** `Extensions::check_changeable(id)` refuses the standard and the built-in themes (`ExtensionError::Builtin`); `delete` calls it, and everything that changes a theme must too. An import under a built-in theme's id is refused with `reserved_id`, also to replace one. The export of a built-in theme is its package under the id without `slotpilot-` (`neon`, in its manifest and as the folder in the ZIP), so it imports as a theme of the user's own beside the built-in one.
- **Their files** are served by the same rules as a package's in the data folder, from the program.

To add one:

1. Make the folder `builtin/extensions/slotpilot-<name>/` with `extension.json` (id `slotpilot-<name>`, `version`, `author` "The SlotPilot contributors", `license` `MIT`, a description of the look without the names of other works or brands, and one theme in `themes` with the id `theme` and the same name), the images it names and a copy of `LICENSE`.
2. Use bundled fonts only. Ship backgrounds as WebP or JPEG at 1920 × 1080, well under 300 KiB each, not as SVG with blur filters, which are slow on a small display (a Raspberry Pi); render such an SVG to WebP in a browser. Logos may stay SVG: check that what `svg::sanitize` leaves still looks right.
3. Add its id to the lists in the tests of `builtin_themes.rs` and `extensions/tests.rs`, and run `cargo test -p slotpilot-store` (also with `--release`, which reads the embedded copy; CI does not run it).
4. Give it a name in every UI language (`themes.builtin.<id>` in `de.ts` and `en.ts`, the map in `ui/src/lib/extensions.ts` and the list in its test). Add it to `builtinThemes` in `ui/scripts/screenshots.ts`, take `pnpm screenshots themes/` and add its pictures to the handbook's themes page (`docs/user/src/operations/themes-and-extensions.md`).

## Themes in the service

The service keeps which theme each area shows, tells the pages when the look changes, and serves themes to them; administrators make and change themes of their own through it.

### The theme of each area

Which theme each area shows is the `appearance` setting in the store's `settings.rs` (`Database::appearance`, `Database::set_appearance`), the type `Appearance`: `{"display": <id or null>, "interface": <id or null>}`, kept as JSON. `null` is the standard, the look the UI has without a theme.

- **Default.** The standard in both areas until a theme is chosen. A database from before themes has no such setting, so an update changes nothing on screen; nothing is migrated or written for it.
- **Fallback when reading.** What cannot be read (not JSON, not an object, a field that is not a string or `null`) is the standard in both areas. An area left out, or given an id no theme can have (neither one of the form of a built-in theme's, `is_valid_id`, nor a part's, `is_part_id`), is the standard in that area alone; so is `standard`, which names the standard itself. Fields the store does not know are ignored.
- **Not checked here.** The store keeps the ids as given and does not look for the themes. Whoever saves a choice checks the ids first; whoever applies it shows the standard in an area whose theme is missing or has a problem, and keeps the choice, so that it holds again once the theme is back.

### Choosing, the status and the revision

`App` keeps the choice as the status tells it, `AppearanceNotice {display, interface, revision}` (`protocol/status.rs`), next to the other notices of the status (as `signup_notice`). `Status.appearance` carries it; `Session::status` leaves a default for `App::status` to fill in.

- **The revision** lives only in memory. It starts at the service's start time in milliseconds (`first_revision`) and goes up by one whenever the look changes through the service, and each change sends the status:
  - a choice (`App::set_appearance`);
  - an upload, and every theme made or changed (`App::themes_changed`);
  - a delete (`App::package_deleted`) and a part removed (`App::part_removed`);
  - a restored backup (`App::restore` reads the choice again with `load_appearance`).

  Pages compare it for being different, not larger: after a restart it is another number. A theme copied into the data folder by hand changes nothing until the page loads again.
- **Choosing.** `App::set_appearance(chosen, check)` holds the notice while `check` looks at the themes and the choice is written, so no other change of the choice comes between. The theme API's check is that each id is a theme without a problem. A delete that comes after the check gives the area the standard again, as below.
- **Deleting a chosen theme.** `App::package_deleted(id)` gives every area that chose one of the package's themes (`<id>/…`) the standard, in the database and the status.
- **What applies.** The status names the ids as chosen; `GET /api/appearance` looks for each theme: one that is gone or has a problem gives `null` (the standard), and `chosen` still names it.

### The theme API

`theme_api.rs` (tag `themes`, all `experimental`):

| Endpoint | Role | What it does |
|---|---|---|
| `GET /api/appearance` | none | `{display, interface, chosen: {display, interface}, revision}`: `display` and `interface` each a `Theme` or `null` (the standard) |
| `GET /api/themes` | none | `[{id, name, version, builtin, own, problem?}]`: `Extensions::themes()`, `own` whether an editor made its package, `problem` as in the list of extensions |
| `GET /api/themes/{package}` | none | the standard (which sets nothing) or a built-in theme as a `Theme`; any other id `unknown_theme` (404) |
| `GET /api/themes/{package}/{part}` | none | a theme of a package as a `Theme`; `unknown_theme` (404), `theme_unusable` (409, with `reason`) |
| `PUT /api/settings/appearance` | administrator | `{display, interface}`, each an id or `null` (`standard` is `null`); answers as `GET /api/appearance`. `unknown_theme` or `theme_unusable` with the area as `field` |

The reads are in `PUBLIC_READS` (`cors.rs`). A `Theme` (`ThemeDto`) is what the UI's generator needs, its values checked by the store:

```json
{
  "id": "club", "name": "Club colours", "version": "1.0.0", "builtin": false,
  "light": {"accent": "#0ea5e9"},
  "dark": {"accent": "#38bdf8", "leader": "#facc15"},
  "fonts": {
    "text": {"family": "Club Sans", "files": [
      {"url": "/api/extensions/club/files/fonts/club-sans.woff2?v=3f1c0a9be2d47c55", "weight": "100 900", "style": "normal"}
    ]},
    "numbers": {"family": "JetBrains Mono", "files": []}
  },
  "logo": {"light": "/api/extensions/club/files/images/logo.svg?v=8d2e61b09a7c4f13", "dark": null},
  "background": {"light": null, "dark": "/api/extensions/club/files/images/track.webp?v=c05b7e2a91d4f068", "fit": "cover"}
}
```

- `light` and `dark` hold every colour the manifest sets, in hex; which area takes which value (the `areas` of `slotpilot.design-values.json`) is for the generator to decide.
- `fonts` has only the slots set; `files` is empty for a bundled or generic family. `weight` is CSS's (`400` or `100 900`) or `null`, `style` `normal`, `italic` or `null`.
- `logo` and `background` give each colour scheme's image as it is in the manifest, `null` where none is given: that the other one stands in is for the generator (it applies to both images). `fit` is `cover` when not given.
- Every address is `/api/extensions/<package>/files/<path>?v=<hash>`, the files being the package's, also for a built-in theme.

`Api` has `appearance()`, `themes()`, `theme(id)` and `setAppearance({display, interface})`, `ui/src/lib/api/themes.ts` the types `Appearance`, `ChosenThemes`, `Theme`, `ThemeFont` and `ThemeSummary`; `Status` (`protocol.ts`) has `appearance`.

### Making and changing themes

Administrators make themes of their own through the service, each in a package of their own, and change those ([Own packages](#own-packages-and-parts-to-copy)); the store does the work in `extensions/edit.rs`, `theme_api.rs` serves it (all `experimental`, `same_origin_only`):

| Endpoint | Store | What it does |
|---|---|---|
| `POST /api/themes` | `Extensions::create_theme(&db, name, copy_of, &PackageTarget)` | `{name, copy_of?, package?}`; 201 with the `Theme` |
| `PUT /api/themes/{package}/{part}` | `Extensions::update_theme(&db, id, &ThemeChange)` | `{name, light, dark, fonts: {<slot>: {family, files?: [{weight, style}]}}, background: {fit}}`; 200 with the `Theme` |
| `PUT /api/themes/{package}/{part}/files/{slot}[?family=&weight=&style=]` | `Extensions::put_theme_file(&db, id, &ThemeSlot, bytes, &FontUpload)` | the body is the file; 200 with the `Theme` |
| `DELETE /api/themes/{package}/{part}/files/{slot}` | `Extensions::delete_theme_file(&db, id, &ThemeSlot)` | 200 with the `Theme` |

- **A new theme** goes where `package` says ([Own packages](#own-packages-and-parts-to-copy)); the theme gets the name as given (1 to 60 characters, not blank, no control characters; `name` otherwise), a new package that name too unless it is given its own, and version `1.0.0`. The theme's id within the package comes from its name as below (`club-colours/club-colours`).
  - **A new package's id** comes from its name (`extensions::id_from_name`): letters and digits in lower case, German and other accented Latin letters written plainly (`Größe` gives `groesse`), anything else one `-`, at most 40 characters, a leading `slotpilot-` taken off (`SlotPilot Neon` gives `neon`), `theme` if nothing is left.
  - **Taken or reserved.** Where the id is taken (any folder in `extensions/`) or reserved (`standard`, `dark`, `tv`, …) it gets `-2`, `-3`, … (`standard-2`), so it is never reserved.
- **A copy** (`copy_of`) of a built-in theme or of any theme of a package in the data folder (also an uploaded one) has its theme, its package's author, description and licence, the files the theme names and the package's texts; of `standard` (or without `copy_of`) it is empty. A theme to copy that is not there is `unknown_theme`, one with a problem `theme_unusable`. The package is built in `.incoming-<random>/`, checked by every rule, renamed into place and marked as the editors' own.
- **The values** (`ThemeChange`) replace the name, `light`, `dark`, `fonts` and `background.fit` at once; the images stay. The body may be a `Theme` as read: what it does not name (the id, the images, the files' `url`) is ignored, and `weight` may be a number or text.
  - Each font slot in `fonts` has its family and, in `files`, the weight and style of each of its files in order. Left out, they stay; shorter than the files the font has, the files past its end are removed (`[]` for a bundled or generic family); longer is refused (`missing_file`), because a file comes in through its slot first.
  - A slot left out is the base's again and its files are removed.
- **The slots** (`ThemeSlot`): `logo-light`, `logo-dark`, `background-light`, `background-dark` take an image, `font-<text|numbers|headings>-<n>` (`n` from 0 to 15) the `n`th file of a font. An unknown slot is `not_found`; deleting a slot with nothing in it changes nothing.
  - **The type** is told by the file's first bytes (`ImageType::detect`; `wOF2`, `wOFF`, `OTTO`, `\0\1\0\0`/`true`), not by `Content-Type`. It must fit the slot (`type_mismatch`), and the rules of a package's files hold (sizes, 8192 pixels a side, `svg::sanitize`, which the stored file has gone through). The server refuses a body over 10 MiB, or over 5 MiB for a font, with `too_large`.
  - **The file's name** is `images/<slot>.<ext>` or `fonts/<slot>-<n>.<ext>`, or with `-2`, `-3`, … where another file has that name. The file it replaces is removed unless another place still names it (a logo that is also a background).
  - **Fonts.** A font file one past the last is added; further is refused. A font without an entry yet needs `family`; `weight` and `style` describe the file, and a file replaced keeps its own unless they are given. Taking a font's file out moves the later ones up; a font left without files whose family is neither bundled nor generic is the base's again.
- **Refused** are the standard and the built-in themes (`check_changeable`, `builtin_theme`, before anything else), a theme not in the data folder (`unknown_theme`), one of an uploaded package (`extension_read_only`), one with a problem (`theme_unusable`), and values against the rules: `ExtensionError::Invalid` becomes `theme_invalid` with `reason` and `field`, named as the theme's reader names it (`dark.accent`, `fonts.text.files[0].weight`, `logo.light`, `name`), which is the body's form; a file's path in the package is not told.
- **How a change is written.** The package keeps every rule at every moment, and its folder is never away:
  1. Under the write lock, the package as it will be is checked by every rule first (`check_package` over the folder with the changes laid on top, so nothing is written for a change refused).
  2. The new file is written to a hidden folder `.incoming-<random>/` of `extensions/` and renamed into the package (`AtomicFile`, never a hidden temporary file in the package's folder, which a listing would refuse with `bad_path`).
  3. The manifest is replaced the same way.
  4. The files no longer named are removed, with folders left empty.

  Every change forgets what was checked of the package ([The extensions folder](#the-extensions-folder)).
- Each change calls `App::themes_changed()`, so the revision of the look changes and every page loads it again; the answer is the theme as `GET /api/themes/{package}/{part}` gives it. A change of the name leaves the package's.
- Two changes at once run one after the other: none loses what the other wrote, and values are never mixed from two bodies.

The theme editor ([ui.md](ui.md#the-theme-editor)) puts the files first and then the values: a font of its own goes in with `PUT …/files/font-text-0?family=…` and is then described by the values. `Api` has `createTheme(name, copyOf?, target?)` (`target` a `PackageTarget`), `updateTheme(id, change)` (`id` the theme's `<package>/<part>`), `putThemeFile(id, slot, file, {family?, weight?, style?})` and `deleteThemeFile(id, slot)`, each answering the `Theme`, and `ui/src/lib/api/themes.ts` the types `NewTheme`, `ThemeChange`, `ThemeFontChange`, `ThemeFontStyle`, `ThemeSlot`, `ThemeFontSlot` and `ThemeFontUpload`.

## Layouts

A layout is a part of a package, an entry of its list `layouts`: a race view of one's own, made of blocks (small views such as the clock, the standings or the lane cards; [views.md](views.md#blocks)) placed on a grid. Besides its `id` and `name` it holds its variants, read by `LayoutFile::from_value` in `crates/slotpilot-store/src/layout_file.rs` (it reuses the rules of `theme.rs` for paths and images).

The schema describes it in `$defs/layout`, `layout_variant` and `layout_block`; the examples are `extension.v1.layout.json` (every variant, an image, a plugin's block, settings of each form), `extension.v1.layout-starter.json` (the starter layout, below) and `extension.v1.invalid-layout-*.json` (one per rule).

```json
{
  "format": "slotpilot.extension", "api": 1,
  "id": "club-tv", "name": "Club TV", "version": "1.0.0",
  "layouts": [{ "id": "tv", "name": "Club TV", "variants": {
    "wide": { "columns": 12, "rows": 12, "fit_rows": [0, 11], "fit_columns": [], "padding": [32, 40], "gap": 24,
      "blocks": [
        { "block": "header", "x": 0, "y": 0, "w": 12, "h": 1, "settings": { "weather": true } },
        { "block": "lane-cards", "x": 0, "y": 1, "w": 12, "h": 10 },
        { "block": "image", "x": 9, "y": 11, "w": 3, "h": 1, "image": "images/sponsor.png", "settings": { "fit": "contain" } },
        { "block": "3d-board/board.wind", "x": 0, "y": 11, "w": 9, "h": 1 } ] },
    "tall": { "columns": 6, "rows": 16, "blocks": [ … ] },
    "phone": { "columns": 1, "rows": 4, "blocks": [ … ] } } }]
}
```

### Variants

`variants` holds up to three variants by the shape of the screen (`VariantName`, sizes from `VariantName::reference_size`):

- `wide` (required): screens at least as wide as high, made for 1600 × 900 design pixels;
- `tall`: higher ones, 900 × 1600;
- `phone`: higher ones under 600 pixels wide, 390 × 844.

A design pixel is drawn as large as the screen allows (`min(100vw / W, 100vh / H)`); a layout always fills a whole page. A variant left out falls back to `tall`, then `wide`; the UI picks the variant, the store only reads them (`Variants::get`, `Variants::present`).

### The grid

A variant (`Variant`) is a grid:

- `columns`, `rows` (required): 1 to 24 (`MAX_GRID`).
- `fit_rows`, `fit_columns`: rows and columns, counted from 0, that take the size of their content (`auto`); each one of the grid and named once. The others share the room left equally (`minmax(0, 1fr)`). None if left out.
- `padding`: the room around the grid in design pixels, `[top and bottom, left and right]` as CSS writes two values, each 0 to 200 (`MAX_SPACING`); `[0, 0]` if left out.
- `gap`: the room between two cells, 0 to 200; 0 if left out.
- `blocks` (required): up to 40 (`MAX_BLOCKS`), drawn in their order, so a later block lies over an earlier one where they overlap (allowed).

### Blocks

A placed block (`PlacedBlock`):

- `block`: its type, one built in (`clock`) or one of a plugin (`<package>/<plugin>.<name>`, the plugin's id and the block's name), by the same forms as the UI's directory of blocks (`is_block_type`; [views.md](views.md#blocks), where a test of `layout_file.rs` holds the two in step). A type no block has, such as a plugin's that is not there, is no error: the UI leaves its cells empty.
- `x`, `y`: its first column and row, from 0; `w`, `h`: how many it spans, at least 1. The block must lie wholly on the grid (`x + w ≤ columns`, `y + h ≤ rows`).
- `image`: only for the blocks `image` and `logo` (`IMAGE_BLOCKS`; on another block `unknown_value`), an image of the package; optional.
- `settings`: the block's own, up to 32 (`MAX_SETTINGS`), keys of a lowercase letter and up to 31 of `a-z 0-9 _` (`MAX_SETTING_KEY_CHARS`), each value a text of up to 500 characters (`MAX_SETTING_TEXT_CHARS`), a number or `true`/`false` (`SettingValue`). Which settings a block takes, and their ranges, is the block's affair: the UI passes over a key it does not know and gives a value of the wrong form its default.

Everything left out gets its default as the layout is read, so a `LayoutFile` is written back with every value of the grid (`Serialize`, in the manifest's form, which reads back the same); a block's `image` and empty `settings` are left out.

Whether a race view built into the UI is drawn as a stack of its old parts is an internal mark of the UI's built-in layouts and never part of a package: a package's layout is always drawn as a grid.

### Limits and checks of a layout

- Any key the format does not know, in the layout, a variant or a block, also a variant of another name, is refused as `unknown_value`. The first rule broken is told with its field, named as in the manifest: `layout.variants.wide.blocks[3].x`, `layout.variants.tall.fit_rows[1]`, `layout.variants.wide.blocks[0].settings.weather`.
- The reasons:
  - `bad_manifest`: `layout` is not an object;
  - `bad_value`: `variants` or `wide` missing, a variant or block not an object; a number not a whole one of its range; a row or column of `fit_rows`/`fit_columns` not of the grid or named twice; `padding` not two spacings; more blocks than allowed; a block's type not of the forms; a block past the grid's edge (told at `x` or `y`); `settings` not an object, too many, a key not of the form, a value neither a text of its length, a number nor `true`/`false`;
  - `bad_path`, `unsafe_path`, `wrong_file_kind`: an image's path against the rules or not an image.
- The images it names, with their place, come from `LayoutFile::files()` (`FileUse`); whether they are in the package is checked with the package. Besides the manifest a layout holds the files any package may (code is refused, `forbidden_file`).
- The schema says all of this but what compares values with each other: that a row or column of `fit_rows`/`fit_columns` is one of the grid and that a block lies wholly on it (it knows only the largest grid).
- `tests/schema.rs` lists the examples relying on it (`PARSER_ONLY`) and holds the schema's limits, variants, the pattern of a block's type, the settings and `IMAGE_BLOCKS` in step with the code's. The unit tests of `layout_file.rs` hold a table of every rule with its reason and field; the UI's mirror of the rules (`ui/src/lib/blockLayouts/validate.ts`, [views.md](views.md#the-layout-format-in-the-ui)) is tested against the same table and the examples.
- `layout_file::migrate(api, value)` brings a layout of an older `api` up to date; at version 1 there is nothing to do. The extension interface keeps its major version while layouts gain additions (a new block or setting is no breaking change).

### The starter layout

`starter_layout()` is the layout a new one starts with, without files: the clock (whose weather is on by default), the lane cards and the standings in all three variants, across and upright the logo too. Across, the standings stand in a narrow column on the right of the cards, upright and on a phone below them, so the starter shows blocks put together rather than the TV big screen again. A layout made from an earlier starter keeps its blocks: only new layouts start on this one. It is read from `schemas/examples/extension.v1.layout-starter.json` (`include_str!`), the one source for the service and the UI, which imports the same file; a test holds that it is that example.

### Layouts in the store

Layouts are parts of packages like themes and certificate designs and go the same ways: import (also replacing), export and delete of their package, serving their images (`package_file`), the stamp cache, the write lock and the staging folders. A package copied in by hand is checked by the same rules. The race views built into the UI are no packages.

- `Extensions::layouts()` lists the layouts of the packages in the data folder, sorted by id, with their packages' problems (`LayoutEntry`, a `PartEntry`; the part's id stands in for a name it cannot read). A package whose manifest cannot be read leniently has none (it is in `list`).
- `Extensions::layout(id)` is one of them by `<package>/<part>`, `None` for anything else.
- `LayoutEntry::layout()` is the checked `LayoutFile`, `None` for a layout with a problem.

### Making and changing layouts

Administrators make layouts, each in a package of their own, and change those ([Own packages](#own-packages-and-parts-to-copy)) through the store's `extensions/edit_layout.rs`, which works as the certificate design editor ([Making and changing certificate designs](#making-and-changing-certificate-designs)) and shares the theme editor's helpers (`edit.rs`). Each answers the `LayoutEntry` as listed after the change:

| Store | What it does |
|---|---|
| `Extensions::create_layout(&db, name, LayoutStart, &PackageTarget)` | a new layout: `Starter`, `CopyOf(id)` or `Given(&layout)`, where the target says |
| `Extensions::update_layout(&db, id, &LayoutChange)` | `{name, layout}`: the name and the whole layout at once |
| `Extensions::put_layout_file(&db, id, path, bytes)` | puts an image into the package at `path` |
| `Extensions::delete_layout_file(&db, id, path)` | takes an image out that nothing names |

- **A new layout** goes where its `PackageTarget` says ([Own packages](#own-packages-and-parts-to-copy)), named as given (as a theme's; `name` otherwise), with what it starts from. A new package's id comes from its name as a theme's does (`layout` if nothing is left), with `-2`, `-3`, … where it is taken or reserved (a layout named "TV" gets the package `tv-2`); the layout's id within the package from its name (`tv-2/tv`).
  - `LayoutStart::Starter`: `starter_layout()`, without files.
  - `LayoutStart::CopyOf(id)`: the layout of a package of the data folder (also an uploaded one), its package's author, description and licence, the images it names and the package's texts. Anything else is `ExtensionError::Unknown` (a theme's or a design's id, a built-in view's, an id nobody has); a layout with a problem is `ExtensionError::Unusable`.
  - `LayoutStart::Given(&value)`: a manifest's `layout` given whole, such as a race view built into the UI as a template ("copy as a layout of one's own"). It is read by `LayoutFile::from_value` first, so what is refused has its field; it can name no image of its own (`missing_file`).
- **The layout** (`LayoutChange.layout`) is a manifest's `layout` as JSON, read by `LayoutFile::from_value`, so what is refused has its field as in the manifest (`layout.variants.wide.blocks[3].x`); a layout as read (`Serialize`) can be given back as it is. It replaces every variant at once (a variant left out is gone); its package's name, version, author, description and licence stay. The images it named before and names no longer are removed, unless another part names them. Only a layout of the editors' own package is changed (`extension_read_only` otherwise).
- **Images go by their path** in the package, put first and named by the layout after, as a certificate design's files.
  - **Putting** replaces one at the same path; its type is told by its first bytes and must fit the extension (`type_mismatch`). A path that is no image (`.png .jpg .jpeg .webp .svg`), a font, the manifest or a text included, is `forbidden_file`, as a layout names only images. An SVG is stored as `svg::sanitize` leaves it.
  - **Deleting** an image the layout still names is `missing_file` with the field that names it (`layout.variants.tall.blocks[1].image`); one not there changes nothing. An image put and never named stays until it is deleted.
- **How a change is written** is the theme editor's way: the write lock, the package checked by every rule first, new files by way of `.incoming-<random>/`, then the files no longer named removed.
- Making and changing a layout leaves whether it is on: a new one (a copy of one that is off too) is on, one changed stays as it was.

### Layouts in the service

`layout_api.rs` (tag `layouts`) and `views_api.rs` (tag `views`), all `experimental`, serve the layouts to anyone, since every display may show one; the three reads are in `PUBLIC_READS` (`cors.rs`). Administrators make and change layouts there by the store's functions above (`same_origin_only`, not in `PUBLIC_READS`). The race views built into the UI are no packages and are not served.

| Endpoint | Role | What it does |
|---|---|---|
| `GET /api/layouts` | none | `[{id, name, version, enabled, own, variants, problem?}]` (`LayoutSummary`): `Extensions::layouts()`; `variants` the names of those it has (`wide`, `tall`, `phone`), none for a layout with a problem; `enabled` and `own` from one read of `Database::extension_states()` |
| `GET /api/layouts/{package}/{part}` | none | a `LayoutDetail`, also of a layout that is off; `unknown_layout` (404, also for a theme's id or a built-in view's), `layout_unusable` (409, with `reason`) |
| `POST /api/layouts` | administrator | `{name, copy_of?, layout?, package?}` (`NewLayout`; `package` a `PackageTarget`, [Own packages](#own-packages-and-parts-to-copy)): `create_layout` with `LayoutStart::CopyOf`, `Given` or, with neither, `Starter`; `copy_of` and `layout` together are `bad_request`; 201 with the detail |
| `PUT /api/layouts/{package}/{part}` | administrator | `{name, layout}` (`LayoutChange`): `update_layout`; 200 with the detail; a layout of an uploaded package is `extension_read_only` (409) |
| `PUT /api/layouts/{package}/{part}/files/{*path}` | administrator | the body is the image: `put_layout_file`; 200 with the detail |
| `DELETE /api/layouts/{package}/{part}/files/{*path}` | administrator | `delete_layout_file`; 200 with the detail |
| `GET /api/views` | none | `{revision, layouts, plugins}` (`ViewPackages`): every layout that is on and has no problem, sorted by id, each as `GET /api/layouts/{package}/{part}` gives it; every plugin that runs (on, its package's plugins approved) and has no problem, sorted by id, as `ViewPlugin` ([plugins.md](plugins.md#the-plugins-in-the-service)) |

- **A `LayoutDetail`** (`layout_api::DetailDto`) is `{id, name, version, enabled, own, layout, files}`, `id` the layout's `<package>/<part>`, `version` its package's. `files` gives the address of each image the layout names (`LayoutFile::files()`) by its path, as a certificate design's.
  - `layout` is the store's `LayoutFile` as it serialises, every default filled in (the manifest's form, so the store reads it back as it is and the editor can send it back changed).
  - Its schema comes from the store's types (`Layout`, `LayoutVariants`, `LayoutVariant`, `LayoutBlock`, `LayoutSettingValue`, derived behind the store's feature `openapi`), with `padding` a pair (`prefixItems`), so the UI's generated type has the shape of `LayoutFile` in `ui/src/lib/blockLayouts/format.ts` (a test in `api/layouts.test.ts` holds both ways).
- **The body of a change** goes to the store as JSON (`LayoutChange.layout`), not through a typed DTO, so every refusal has its field and reason from `LayoutFile::from_value`. The store names fields as the manifest does (`layout.variants.wide.blocks[3].x`), which is the body's form too, so they go out as they are. `Invalid` is `layout_invalid` (400) with `reason`, `file` and `field`, `Unknown` `unknown_layout`, `Unusable` `layout_unusable` with `reason`.
- **Images** go by their path in the package, as a certificate design's files; the route takes a body of up to 10 MiB (`DefaultBodyLimit`, the largest image), more is `too_large` (413).
- **The revision of the views.** `App` keeps a revision of the race views of packages beside that of the look (`App::views_revision`), which the status carries as `views_revision`. Like the look's it starts at the time of the start in milliseconds, so compare it for being different.
  - `App::views_changed()` raises it and sends the status: after each layout made or changed (each answer of the four writing endpoints above), each package uploaded, deleted, switched or approved, and each part removed. `App::restore` raises it too (the packages and the rows of `extension_state` come with the backup).
  - A layout copied into the data folder by hand changes no revision. `GET /api/views` reads the revision before the layouts, so a change while it reads gives a status with a revision that differs from the one it answered, and the display reads again.

`Api` has `layouts()`, `layout(id)` and `viewPackages()`, and for administrators `createLayout({name, copy_of?, layout?, package?})`, `updateLayout(id, {name, layout})`, `putLayoutFile(id, path, file)`, `deleteLayoutFile(id, path)` and `setExtensionEnabled(id, enabled)` (each `id` a layout's `<package>/<part>`), each layout answer a `LayoutDetail`; `ui/src/lib/api/layouts.ts` has the types `LayoutSummary`, `LayoutDetail`, `LayoutVariantName`, `ViewPackages`, `ExtensionEnabled`, `NewLayout` and `LayoutChange` (the last two with the layout typed as the UI's `LayoutFile`, so a layout of the editor goes as it is).

The handbook describes the format for clubs in `docs/user/src/reference/layout-format.md`; keep it in step with this section.

## Certificate designs

A certificate design is a part of a package, an entry of its list `certificates`: one A4 page with fields placed on it, printed beside the five designs built into the UI. Those five are designs of this format too, kept as data in the UI ([Drawing a certificate design](#drawing-a-certificate-design)). Besides its `id` and `name` it holds the design, read by `CertificateFile::from_value` in `crates/slotpilot-store/src/certificate_file.rs`, the counterpart of `ThemeFile` (it reuses the rules of `theme.rs` for colours, families, font files and paths).

The schema describes it in `$defs/certificate`; the examples are `extension.v1.certificate.json` (every kind of field), `extension.v1.certificate-minimal.json` and `extension.v1.invalid-certificate-*.json` (one per rule).

```json
{
  "format": "slotpilot.extension", "api": 1,
  "id": "club-frame", "name": "Club frame", "version": "1.0.0",
  "certificates": [{
    "id": "frame", "name": "Club frame",
    "page": "landscape",
    "paper": "#fffdf5",
    "background": { "file": "images/frame.svg" },
    "logo": "images/club.svg",
    "fonts": [{ "family": "Club Serif", "files": [{ "file": "fonts/club-serif.woff2", "weight": "400 700", "style": "normal" }] }],
    "fields": [
      { "kind": "text", "text": "Certificate", "x": 20, "y": 18, "width": 257, "height": 24,
        "font": { "family": "Club Serif", "weight": 700 }, "size": 44, "min_size": 28, "color": "#1f2937", "align": "center" },
      { "kind": "place", "x": 118.5, "y": 52, "width": 60, "height": 28, "size": 60 },
      { "kind": "values", "x": 40, "y": 122, "width": 217, "height": 22, "size": 16, "layout": "row", "label_size": 9, "label_color": "#6b7280" },
      { "kind": "logo", "x": 20, "y": 172, "width": 40, "height": 30, "fit": "contain" },
      { "kind": "image", "file": "images/sponsor.png", "x": 120, "y": 172, "width": 50, "height": 25 }
    ]
  }]
}
```

### The page

- `page` (required): `portrait`, 210 × 297 mm, or `landscape`, 297 × 210 mm (`Page`, with `width()` and `height()`).
- `paper`: the colour under the background, in hex; `#ffffff` if left out (`DEFAULT_PAPER`).
- `background`: `{file}`, an image of the package (PNG, JPEG, WebP or SVG, which is sanitised as a theme's) that covers the whole page.
- `logo`: the design's own logo, an image of the package. The field `logo` shows it first, then the chain of logos of printouts ([ui.md](ui.md#printing)).
- `fonts`: up to 8 families of the design's own (`MAX_FONTS`), each a `family` named once with its `files` (1 to 16, as a theme's font files: `file`, `weight`, `style`). A family of its own may have the name of a bundled one; the design's own is meant then.
- `fields` (required): up to 60 fields (`MAX_FIELDS`), drawn in their order, so a later one lies over an earlier one.

### Fields

Every field has `kind` and these:

- **Its place** in mm from the page's top left corner: `x`, `width`, `height` and either `y` or `follows` (`Placement`), width and height at least 1, and the field wholly on the page.
- **Numbers.** Each length has at most one decimal (`Tenths`, which keeps them exact and written as given). Sizes in pt, line widths and line heights have two decimals, letter spacing in em three (`Fixed<P>`, a signed count of its smallest steps).
- `rotate` (`Field::rotate`, `Fixed<1>`, −180 to 180 degrees, 0 if left out) turns it about its middle; it changes nothing of where fields start.
- `id` (of the form of a package's id, each given once) names a field others can follow.

- **`follows`** (`Follows {field, gap}`): the field starts at the end of the field `field` (by its id; the field just before it if left out), which must come earlier in `fields`, and `gap` mm (−page height to page height, 0 if left out).
  - A field that shows nothing takes no room: it ends where it would have started (for one that follows another, at the end of the field it follows, its own gap left out).
  - A field aligned to the top (`valign: top`) ends below its text when that is shorter than the field (fewer lines, a smaller size to fit, fewer values).
  - The store checks that ids are unique, that every `follows.field` names an earlier field and that, with every field showing, a following field stays on the page (`check_order`); what is shown is known only when drawing.

Texts (`TextSource`), each with how it looks (`TextStyle`):

| `kind` | Shows |
|---|---|
| `text` | `text`, a text of the design's own, 1 to 500 characters (`MAX_TEXT_CHARS`), line breaks kept, with placeholders (below) |
| `place` | the place as an ordinal; `PlaceStyle`: `scale_by_digits` (two digits at 70 %, three or more at 50 %, as `digitScale`), `suffix {scale, color, gap}` (the suffix's size as a share of the number's, its colour, the room before it in em) and `word {size, color, gap, letter_spacing}` (the word "Place" after the number, `gap` in mm; none if left out) |
| `name` | the driver's or the team's name |
| `drivers` | a team's drivers, joined by " · "; empty for a driver alone |
| `car` | the car |
| `run` | what the run was (the built-in designs' subtitle) |
| `event`, `location`, `date` | the event, where and when |
| `signature` | a line at the top of the field (`line_color`, the text's colour if left out; `line_width` in mm, 0.3 if left out), the caption `text` under it (with placeholders, `{signature}` if left out) |
| `values` | the values of the run the built-in designs show, each with its label (`ValuesStyle`): `layout` `row` (side by side, the value over its label, the default), `column` (a line each, "label: value") or `table` (a line each, the label left in 40 %, the value right); `label_size` (half the size if left out), `label_color` (the text's colour), `label_font` (the field's font), `label_letter_spacing`, `label_uppercase`, `label_gap` (between value and label in a row, 0.5 mm), `rule_color` (the labels' colour), `rule_width` (lines above and below, 0), `divider_width` (between the values, 0), `padding` (inside the lines of a row, above and below each value of a table, 0), `label_above` (in a row, the label over its value), `cell` (a box round each value), `cell_gap` (between the cells of a row, 0), `icon_size` (mm, 8, `DEFAULT_ICON_SIZE`) and `per_value` (by the names of `VALUE_IDS`, each `PerValue {color, label_color, fill, border_color, weight, icon}`: what differs from the block, the share of a row's width, an icon above the value; a name not of the list is `unknown_value`) |

- `size` (required): in pt, 4 to 400, at most two decimals (`MIN_TEXT_SIZE`, `MAX_TEXT_SIZE`).
- `min_size`: in pt, from 4 up to `size`; half of `size` if left out (to a tenth below, not under 4). `wrap_size`: from `min_size` up to `size`, `min_size` if left out. A text that does not fit its field is made smaller down to `min_size`, then wrapped at `wrap_size`; what is still too long runs out of the field and is never cut off.
- `font`: `{family, weight?, style?}`, a bundled family (`slotpilot.bundled-fonts.json`, all loaded by the certificates' print view), a generic one or one of `fonts`; `weight` a whole number from 1 to 1000, `style` `normal` or `italic`. `Inter`, 400, `normal` if left out.
- `color`: in hex, `#000000` if left out. `align`: `left`, `center` (the default) or `right`; `valign`: `top`, `middle` (the default) or `bottom`.
- `line_height` (0.5 to 3, 1.15 if left out), `letter_spacing` (em, −0.5 to 2, 0 if left out), `balance_spacing` (`true` if left out: a centred text gets the room of its letter spacing before its first letter too, so it stands in the middle) and `uppercase` (`false` if left out).
- `shadow` (`Shadow {x, y, color}`, none if left out): a sharp copy behind the text, `x`/`y` in mm (−10 to 10, a tenth), `color` black if left out. `box` (`BoxStyle`, none if left out): a box behind the text, as large as the text and its padding (for a values block, the whole block), its border in the text's colour if it names none.
- **Boxes** (`BoxStyle`, read by `box_style`/`nested_box`, `BOX_KEYS`): `fill` (none if left out), `border_color`, `border_width` (mm, 0 to 5, `LINE_WIDTH`), `border_style` (`solid`, `dashed`), `radius` (mm, 0 to 150), `skew` (degrees, −45 to 45: the top to the right, the bottom to the left, about the middle) and `padding_x`/`padding_y` (mm, 0 to 20).

  A text's `box`, an image's `box` (its frame, as large as the field; border black if left out) and a values block's `cell` are such objects; a field of the kind `box` has the same keys flat, its fill as `color` and without padding (`FieldContent::Box(BoxStyle)`).

**Placeholders.** A free text and a signature's caption may name values of the certificate in braces:

- **Syntax.** `{name}`, `{name|format}` and `{t:word}`, `{{` and `}}` for the braces themselves; a line whose values are all empty is left out.
- **The vocabulary.** What a text may name is a vocabulary (`placeholders::Vocabulary` in `crates/slotpilot-store/src/placeholders.rs`, independent of certificates). A certificate's is `certificate_file::VOCABULARY`: `PLACEHOLDERS` (`place` with the format `number`, `name`, `drivers` with `comma`, `car`, `run`, `event`, `location`, `date`, `signature`, `location_date` with `dot`, `event_run` with `slash` and `dash`) and `WORDS` (the words of `{t:…}`). `placeholders::problem` refuses anything else as `unknown_placeholder`, naming the placeholder and the known ones.
- **The UI's mirror.** The UI fills them in by the same rules (`ui/src/lib/placeholders.ts`, its vocabulary in `ui/src/lib/certificateDesign/vocabulary.ts`). A test of `certificate_file.rs` reads that file and holds both lists in step, and the names of the values, `CERTIFICATE_VALUES` against `VALUE_IDS`.
- **The `text` block of a layout** takes the same rules with a vocabulary of the race views (`ui/src/lib/blocks/textPlaceholders.ts`); the names both have, `event`, `location` and `date`, mean the same in both ([views.md](views.md#the-blocks-of-design)). The service does not check a layout's texts: a text against the rules shows as written.

Images (`ImageSource`), each with `fit`, `contain` (the default: all of it, as large as fits) or `cover` (the whole field, cut where it sticks out), and `align`/`valign` (where an image that does not fill its field sits, the middle if left out): `logo` (as above), `driver_photo`, `car_image` and `image` (`file`, an image of the package); each may have a `box`, its frame.

Shapes: `line`, a line along the top of the field (`color`, `thickness` in mm, 0.05 to 10, 0.3 if left out), and `box`, the field filled with `color`, with a border, round corners and a slant as a box has them.

A field takes only the keys of its kind (`FieldKind::keys`). Everything left out gets its default as the design is read, so a `CertificateFile` holds every value and is written back with all of them (`Serialize`, in the manifest's form, which reads back the same).

### Limits and checks of a certificate design

- Any key the format does not know, in the design or in a field (also one of another kind, such as `fit` on a text), is refused as `unknown_value`. The first rule broken is told with its field, named as in the manifest: `certificate.fields[3].x`, `certificate.fields[0].font.family`, `certificate.fonts[1].files[0].weight`.
- The reasons:
  - `bad_value`: a page, kind, alignment, fit or layout not of the list; a number not of its range or with more decimals; a field past the page's edge (told at `x` or `y`); `min_size` over `size`, `wrap_size` outside `min_size` and `size`; a free text empty or too long;
  - `bad_value` of following fields and ids: `y` beside `follows`, a `follows.field` that names no earlier field, a following field off the page with every field showing (told at `follows.gap`), an `id` given twice;
  - `bad_value` of counts: more fields or fonts than allowed, a font without files or named twice;
  - `bad_id`: an `id` or `follows.field` of other characters;
  - `unknown_placeholder`: a placeholder the vocabulary does not know, or a brace without its partner;
  - `bad_color`: a colour not in hex;
  - `bad_family`: a family's name with other characters;
  - `unknown_family`: a field's family that is neither bundled, generic nor one of `fonts`;
  - `bad_path`, `unsafe_path`, `wrong_file_kind`: a file's path against the rules or of the wrong kind for its place.
- The files it names, with their place and whether a font or an image is wanted, come from `CertificateFile::files()` (`FileUse`, as for themes): the background, the logo, the fonts' files, the images of `image` fields and the icons of a values block's `per_value` (`certificate.fields[3].per_value.best.icon`). Whether they are in the package is checked with the package.
- The schema says all of this but what compares values with each other: that a field lies wholly on the page (it knows each value's own bound per page), that `min_size` is not over `size`, that a field's family is one the design has, that `fonts` names each family once, which fields a field may follow, and which placeholders a text names (its description lists them).
- `tests/schema.rs` lists the examples relying on it (`PARSER_ONLY`) and holds the schema's limits, kinds, pages and keys per kind in step with the code's.
- The UI mirrors these checks in `ui/src/lib/certificateDesign/validate.ts`, tested against the same examples and the store's table of rules ([Drawing a certificate design](#drawing-a-certificate-design)).
- `certificate_file::migrate(api, value)` brings a design of an older `api` up to date; at version 1 there is nothing to do.

`starter_design()` is the layout a new design starts with: portrait, bundled fonts only, no files, with the logo, a title (the free text "Certificate", for the club to change), the event, the place, the name, the drivers, the car, the values, the location, the date and the signature.

The handbook describes the format for clubs in `docs/user/src/reference/certificate-format.md`; keep it in step with this section.

### Certificate designs in the store

Certificate designs are parts of packages like themes and go the same ways: import (also replacing), export and delete of their package, serving their fonts and images (`package_file`), the stamp cache, the write lock and the staging folders. A package copied in by hand is checked by the same rules.

- `Extensions::certificate_designs()` lists the designs of the packages in the data folder, sorted by id, with their packages' problems (`CertificateEntry`, a `PartEntry`; the part's id stands in for a name it cannot read). A package whose manifest cannot be read leniently has none (it is in `list`).
- `Extensions::certificate_design(id)` is one of them by `<package>/<part>`, `None` for anything else (also a theme's id or a built-in design's name).
- `CertificateEntry::design()` is the checked `CertificateFile` and `page()` its page, both `None` for a design with a problem.
- `Extensions::themes()` holds no certificate designs, and `Extensions::theme(id)` finds none; the theme editor (`extensions/edit.rs`) changes only themes, and the functions below only certificate designs.

### Making and changing certificate designs

Administrators make designs, each in a package of their own, and change those ([Own packages](#own-packages-and-parts-to-copy)) through the store's `extensions/edit_certificate.rs`, which works as the theme editor's code and shares its helpers (`edit.rs`: the name's check, the id from the name, `new_package`, `add_package`, `part_to_copy`, `own_part`, `change_package`, `ready_file` for a file's checks). Each answers the `CertificateEntry` as listed after the change:

| Store | What it does |
|---|---|
| `Extensions::create_certificate_design(&db, name, copy_of, &PackageTarget)` | a new design, the starter layout or a copy, where the target says |
| `Extensions::update_certificate_design(&db, id, &CertificateChange)` | `{name, design}`: the name and the whole design at once |
| `Extensions::put_certificate_file(&db, id, path, bytes)` | puts a file into the package at `path` |
| `Extensions::delete_certificate_file(&db, id, path)` | takes a file out that nothing names |

- **A new design** goes where its `PackageTarget` says ([Own packages](#own-packages-and-parts-to-copy)), named as given (as a theme's: 1 to 60 characters, not blank, no control characters; `name` otherwise), with `starter_design()`. A new package's id comes from its name as a theme's does (`certificate` if nothing is left), with `-2`, `-3`, … where it is taken or reserved; the design's id within the package from its name. A design named "Classic" gets `classic/classic`.
- **A copy** (`copy_of`) has the design of a package of the data folder (also an uploaded one), its package's author, description and licence, the files the design names and the package's texts. Anything else is `ExtensionError::Unknown`: a theme's id, a built-in design's name (`classic`, …), an id nobody has; a design with a problem is `ExtensionError::Unusable`. The UI copies a built-in design with the editor's calls instead (`copyBuiltinDesign`, [results.md](results.md#certificates)).
- **The design** (`CertificateChange.design`) is the design's values as JSON, read by `CertificateFile::from_value`, so what is refused has its field as the reader names it (`certificate.fields[3].x`); a design as read (`Serialize`) can be given back as it is. It replaces page, paper, background, logo, fonts and fields at once; its package's name, version, author, description and licence stay. The files it named before and names no longer are removed, unless another part names them. Only a design of the editors' own package is changed (`extension_read_only` otherwise).
- **Files go by their path** in the package, not by a place in the design: fields are added, moved and removed in the editor before a design is saved, so a file cannot belong to a field's index. The editor puts a file first (any free path by the package's rules, such as `images/background.svg` or `fonts/club-serif-0.woff2`), then saves the design that names it; a design naming a file the package lacks is `missing_file`.
  - **Putting** a file replaces one at the same path (its hash, and so its address, changes). The design is not changed. A refusal names the path as its `file`.
    - Its type is told by its first bytes (`ImageType::detect`, the font signatures as for themes) and must fit the path's extension (`type_mismatch`).
    - A path that is no image (`.png .jpg .jpeg .webp .svg`) nor font (`.woff2 .woff .ttf .otf`), such as the manifest, a licence or a text, is `forbidden_file`; a path against the rules `bad_path` or `unsafe_path`, one differing from another only in case `duplicate_path`.
    - The limits of a package's files hold (sizes, 8192 pixels a side), and an SVG is stored as `svg::sanitize` leaves it.
  - **Deleting** a file the design still names is refused as `missing_file` with the field that names it (`certificate.background.file`) and the path as `file`, one another part names as `duplicate_path`; a file not there changes nothing. Folders left empty go with it.
  - A file put and never named (a save that failed, an editor closed) stays until it is deleted; a change of the design removes only files it named before.
- **How a change is written** is the theme editor's way: the write lock, the package as it will be checked by every rule first, new files by way of `.incoming-<random>/`, the manifest replaced, then the files no longer named removed, so a listing never sees half a package; every write forgets what was checked of it. Two changes at once run one after the other and lose nothing.

### Certificate designs in the service

`certificate_api.rs` (tag `certificates`, all `experimental`) serves the designs of the packages to anyone, since anyone may print certificates; both reads are in `PUBLIC_READS` (`cors.rs`). Administrators make and change them there too, by the store's functions above (`same_origin_only`, not in `PUBLIC_READS`).

| Endpoint | Role | What it does |
|---|---|---|
| `GET /api/certificate-designs` | none | `[{id, name, version, own, page?, problem?}]` (`CertificateDesignSummary`): `Extensions::certificate_designs()`; `own` whether an editor made its package; `page` is missing for a design with a problem, `problem` as in the list of extensions |
| `GET /api/certificate-designs/{package}/{part}` | none | a `CertificateDesignDetail`; `unknown_certificate_design` (404, also for a theme's id or a built-in design's name), `certificate_design_unusable` (409, with `reason`) |
| `POST /api/certificate-designs` | administrator | `{name, copy_of?, package?}` (`NewCertificateDesign`; `package` a `PackageTarget`, [Own packages](#own-packages-and-parts-to-copy)): `create_certificate_design` with the target; 201 with the `CertificateDesignDetail` |
| `PUT /api/certificate-designs/{package}/{part}` | administrator | `{name, design}` (`CertificateDesignChange`): `update_certificate_design`; 200 with the detail; a design of an uploaded package is `extension_read_only` (409) |
| `PUT /api/certificate-designs/{package}/{part}/files/{*path}` | administrator | the body is the file: `put_certificate_file`; 200 with the detail |
| `DELETE /api/certificate-designs/{package}/{part}/files/{*path}` | administrator | `delete_certificate_file`; 200 with the detail |

A `CertificateDesignDetail` (`DetailDto`) is `{id, name, version, own, design, files}`, `id` the design's `<package>/<part>`, `version` its package's:

- `design` (`CertificateLayout`) is the design as the manifest's `certificate` holds it, every default filled in: `page`, `paper`, `background` (`{file}`, missing for none), `logo` (missing for none), `fonts` (`[{family, files: [{file, weight?, style?}]}]`, `weight` as CSS writes it, `400` or `400 700`) and `fields`.

  Each field (`CertificateField`) is told apart by `kind`, with its place (`CertificateFieldFrame`), a text's look (`CertificateTextStyle`) and what its kind adds, as in the manifest. Lengths in mm are numbers to a tenth, sizes in pt to a hundredth. The store reads `design` back as it is (`CertificateFile::from_value`, a test holds it), so the editor can send it back changed.
- Files stay paths in `design`; `files` gives the address of each file the design names (`CertificateFile::files()`) by its path, `/api/extensions/<package>/files/<path>?v=<hash>` as for themes (`theme_api::file_url`). So a path in the design leads to its address, and an editor can put its own (`blob:`) addresses beside the paths of files not yet saved.
- `certificate_api::usable_design(extensions, id)` is the check the certificate settings use too ([results.md](results.md#certificates)).

Making and changing over the API:

- **The body of a change** is `{name, design}`, `design` a `CertificateLayout` as read (a value with a default may be left out); what else it has is ignored, so a `CertificateDesignDetail` read can be sent back with its name and design changed. `design` goes to the store as JSON (`CertificateChange.design`), not through a typed DTO, so every refusal has its field and reason from `CertificateFile::from_value` rather than serde's `bad_request`.
- **Refusals.** `ExtensionError::Invalid` becomes `certificate_design_invalid` (400) with `reason`, `file` and `field`; the store names a field as in the manifest (`certificate.fields[3].x`), the service as in the body (`certificate_api::body_field`: `design.fields[3].x`, `design` for a design that is not an object; `name` stays). `Unknown` is `unknown_certificate_design` (also a theme's id or a built-in design's name, to change or to copy), `Unusable` is `certificate_design_unusable` with `reason`.
- **Files** go by their path in the package (`{*path}`, e.g. `images/frame.svg`): the type comes from the first bytes and the path's extension, the store's rules hold. The route takes a body of up to 10 MiB, the largest image (`DefaultBodyLimit`, as the theme's file route); a font over 5 MiB (`FileKind::max_bytes` for the path's kind) is refused with `too_large` (413) before the store sees it.
- **Answers.** Each answers the design as `GET /api/certificate-designs/{package}/{part}` gives it (`detail_dto`), with a new `?v=` for each file whose content changed. A file put but not yet named by the design is not in its `files`; the editor shows it from its own `blob:` address until the design that names it is saved.
- **Nothing is told** to other pages: no revision changes, unlike a theme's change (`App::themes_changed()`). The print view and the extensions page read the designs when they open; no page shows them live. Uploading or deleting a package through `extension_api.rs` still raises the revision of the look and that of the views, whatever it holds.

`Api` has `certificateDesigns()` and `certificateDesign(id)`, and for administrators `createCertificateDesign(name, copyOf?, target?)`, `updateCertificateDesign(id, {name, design})`, `putCertificateFile(id, path, file)` and `deleteCertificateFile(id, path)`, each answering the detail, and `ui/src/lib/api/certificateDesigns.ts` the types `CertificateDesignSummary`, `CertificateDesignDetail`, `CertificateLayout`, `CertificateField`, `CertificateFieldKind`, `CertificatePage`, `CertificateFont`, `CertificateTextStyle`, `NewCertificateDesign` and `CertificateDesignChange`.

### Drawing a certificate design

`ui/src/certificates/OwnDesign.svelte` draws one certificate in a design of one's own, and the five built-in designs. The print view and the editor's page draw the same component, so what the editor shows is what is printed.

- **The built-in designs** are field designs kept as data in `ui/src/lib/certificateDesign/builtin/` (`builtinFieldDesigns`; `builtinFieldDesign(name)` gives one as a `CertificateDesignDetail` with its name as its id; `Certificate.svelte` draws them through `OwnDesign`).
  - Their images are files of the UI, `ui/public/certificates/<name>/*.svg` (the classic frame, rule, laurel and seal; the backgrounds of motorsport, retro and kids; the kids' icons of the values), which `designFile` takes besides a package's files (`/certificates/<name>/<file>.svg`).
  - A test holds them valid by the rules of a design of one's own, their files those they name, and their images present.
- **Props.** It takes what every built-in design takes (`DesignProps`: the certificate, the texts, the run, the images and the logo), and beside them:
  - `design`: the `CertificateDesignDetail` (a draft's files may be `blob:` addresses of the page);
  - `origin`: the page's, the only one a `blob:` may have (`location.origin` if left out);
  - `onoverflow(field, over)`: told for each text field after each measuring whether its text runs out of the field (for the editor's hint);
  - `onlayout(tops)`: told where each field starts down the page whenever that changes (the editor's canvas puts its frames there).

- **The page** is `page`'s size in mm (`pageSize`), `paper` as its colour (printed: `print-color-adjust: exact`), the background as an `<img>` covering it, and the fields absolutely placed in their order, in mm (`frameStyle`), sizes in pt (`textStyle`).
- **Where a field starts** is `fieldTops(fields, shown, saved)`: its `y`, or the end of the field it follows (`followedIndex`) and its gap.
  - A field ends at its start and height if it shows something (a text not empty, an image that loads, values there are; a place, a signature, a line and a box always), else where it would have started.
  - A field aligned to the top ends earlier by what it leaves free below its text (`savedRoom`, measured by the action `room` on its block with a `ResizeObserver`).
  - So the lines of a column move up where a certificate lacks one, a name made smaller to fit gives its room to the lines below, and a values block of fewer values too.
- **What each field shows** comes from `ui/src/lib/certificateDesign/render.ts`, pure functions tested with Vitest. A text or an image the certificate lacks draws nothing, as does an image that does not load.
  - `fieldText`: a free text with its line breaks and its placeholders filled in by `filledText`, `placeholderValue` and `placeholderWord` with `fillTemplate` of `ui/src/lib/placeholders.ts`, the place as `ordinal` gives it, the name, a team's drivers joined by " · " and nothing for a driver alone, the car, the run, event, location, date, the signature's caption;
  - `fieldValues`: the certificate's `stats`, which `statsOf`, `seriesCertificatesOf` and `eveningCertificatesOf` fill as for the built-in designs, each with its label `certificate.stat.<id>`;
  - `fieldImage`: the logo, the driver's photo and the car's image as given, an `image` field's file by its path.
- **The logo field** shows `logo` as given, the first of the chain that loads: the design's own (`designLogo(detail, origin)`), else the logo for printouts, else the track's, else the display theme's light logo, else SlotPilot's, so the caller writes `certificateLogos(designLogo(detail, origin), settings, trackLogo, themeLogo)` and loads it as the built-in designs' logo (`loadedLogo`, `FirstLogo`).
- **Files** are looked up by their path in `files` (`designFile`) and used only at an address `isAllowedUrl` takes: a package's file, or a `blob:` of the page's own origin.
- **Fonts.** `designFontCss` writes the `@font-face` rules:
  - each family of the design's own under a name of its own, `slotpilot-certificate-<package>_<part>-<n>` (`ownFamilyName`: the design's id with `_` for its `/`; `draft` for an id not yet given), so it mixes with no font of the same name of a theme or another design;
  - the bundled families the fields use that not every page links (as the theme's CSS does).

  `fontStack` looks a field's family up among the design's own fonts first (one of the name of a bundled family wins), then bundled and generic ones; anything else is drawn in Inter. One `<style>` per set of rules is in the page's head while a certificate uses it (`fontStyles.ts`).
- **Shrink, then wrap.** A text field's text sits in its field as `valign` says (auto margins, `valignStyle`) and uses the `fit` action (`ui/src/lib/fit.ts`) with `min` = `min_size / size` and `wrap` = `wrap_size / size` (`fitOptions`): too wide for one line, it is set smaller down to `min_size`, then wrapped at `wrap_size`. What still does not fit runs out of the field and is never cut off.
  - **Letter spacing** goes on the fitted block itself (`spacingStyle`), so it is in em of the size `fit` sets, with the balancing room as `text-indent` (`balanceStyle`); the line height and capitals go on the field.
  - **Places and values.** A place draws its number, its suffix and its word in spans (`placeParts`, `placeStyles`, `placeScale`). A values block's labels take `labelStyle`/`rowLabelStyle`, its lines and room `valuesBlockStyle`; a table of values is a `<table>`. The values block fits each value (with its label, sized in `em`) the same way.
  - **When it measures again.** The arithmetic is `fitPlan(natural, available, min, wrap)`. The action measures again once fonts load (also a design's own font, which loads only when used), once a new text shows (the sample data changed in the editor) and when its width changes (a field resized).
- **Turns, shadows and boxes.**
  - **Turns and shadows.** A turned field gets `transform: rotate()` (`rotateStyle`; a field of the kind `box` gets its turn and slant from `shapeStyle`), a shadow `text-shadow` (in `textStyle`).
  - **Boxes.** A box is the class `boxed`: its look as custom properties and its padding (`boxStyle`), drawn by its `::before` behind what it holds, slanted with `skewX` about its middle, so it may reach past it. A text's box is an inline block round the text inside the fitted block, which takes the letter spacing then; a values block's box wraps the block (`.values-box`).
  - **Cells of values.** A value's cell (`valueLook`: the block's `cell` with the value's own fill and border, its colours) is a cell of the row round the fitted value, so a slanted cell sticking out never counts as the value's width. A row's columns are the values' weights (`valueColumns`); a value's icon (`valueIcon`) stands above it.
  - **Image frames.** An image's frame (`imageFrame`) is a shape that cuts it (fill, corners, slant) with the image inside its padding, counter-slanted and wider by half its height times the slant's tangent on either side so it fills the shape, and the border over it.
- **Running out.** `onoverflow` tells whether a text runs out of its field (`runsOut`): its block (the fitted text, or the values' block) reaching past the field's height, or its lines wider than the block. The line boxes' own overflow is not counted: a line height below the font's makes the glyphs' room stick out of a field the text fits, so the designs built in, whose line heights follow their old CSS, would otherwise be told to run out.
- **Only what the rules allow is written into styles**: colours in hex (else the default), numbers, the families above. A draft against the rules is drawn with the defaults where it breaks them.

`ui/src/lib/certificateDesign/validate.ts` mirrors the service's checks for an editor: `certificateProblems(design, at = 'certificate')` names every problem as `{reason, field, detail}`, in the order the service checks, so the first is the one the service gives; `at` is where the design is (`design` for the body of a change). Its tests take the examples of `schemas/examples/` and the service's table of rules. Beside it the module has:

- `extensionProblems(manifest)`, which checks a manifest of themes and certificate designs (`manifestProblems` of `appearance/validate.ts` with the check of each list, a design's at its place, `certificates[0]`);
- the limits, `pageSize`, `fieldKinds`, `isTextKind`, `isImageKind`, `fieldKeys(kind)` and `defaultMinSize(size)`;
- the check of placeholders, with `templateProblem` of `ui/src/lib/placeholders.ts`.

**The built-in designs as field designs** draw as their Svelte components did, to the pixel where the format can say it:

- **How they match.** Their fields are placed so the text lands on the same pixels: heights as the line boxes, gaps so that a line drops out as the old column did, line heights a little over the font's own, so no line box is smaller than its glyphs. Their decorations are SVG images.
- **What differs by a fraction of a pixel.** Two things the format cannot reach exactly: an SVG drawn as an `<img>` is rasterised at whole pixels and lands a fraction of a pixel off where the same SVG inline did; and a field's edge in tenths of a mm cannot always meet the 1/64 px a CSS layout of other lengths gave, which moves a glyph by 1/64 px. The pictures of the certificates (`pnpm viewshots`) show both as small differences of anti-aliasing.
- **Minimal.** Its place number has one size (the old design sized it to the room the other rows left), so its rows move with a team's drivers and fewer values instead.
- **Motorsport, retro and kids** are simplified where the format has no word for what their components did:
  - one arrangement of motorsport's podium whether there is a car image or not (the one with it);
  - the event and the run on one line in one style (`{event_run|…}`, no coloured slash or italic run);
  - the kids' title in one colour without turned letters, its name box of one height for a driver and a team, and the place's number on the kids' car as a text over the drawing (`{place|number}`).
- **Motorsport's bar.** The bar beside motorsport's name lines is three boxes, each following its line with a gap of minus its height, so it ends where the lines end.

## Applying a theme

The service only checks themes; the CSS that applies one is made in the browser, by one generator, so that the pages, the editor's drafts and the previews never get two versions of it. A theme applies to the screen only, never on paper: printouts show the standard look in the light colour scheme ([ui.md](ui.md#printing)). Everything is in `ui/src/lib/appearance/`:

- `css.ts`: the generator, a pure function `appearanceCss(theme, area, origin)` with its helpers (`isAllowedUrl`, `themeImage`, `themeLogo`, `familyCss`);
- `validate.ts`: the service's rules for a manifest and its theme, mirrored (`manifestProblems`, which takes the lists of parts it is given, each with the check of its parts, themes alone unless told otherwise (`themePart`); `themeProblems`, with the reasons of `Reason::code`), `isValidId` and `isPartId` for the ids of packages and parts, and the rules of single values the generator uses (`isColor`, `isFamily`, `isWeight`, `checkPath`, `fileKind`, `isValidId`, `isReservedId`);
- `state.svelte.ts`: the look the page shows (`appearance`, an `AppearanceState`): the theme of each area, the logos and the revision, the first load and the live switch.

### The CSS

`appearanceCss` gives, for one area, the `@font-face` rules the theme needs and per colour scheme one rule `:root[data-area='<area>'][data-theme='light|dark'] { … }`. With three conditions it weighs 0,3,0 and wins over every base rule of `app.css` (0,2,0, [Areas](#areas)). The standard (`null`) and a theme that sets nothing give an empty string. Per colour scheme, in the order of the list of design values:

- **Colours**: each public colour of the area (its `areas` in `slotpilot.design-values.json`; the theme API gives them unfiltered), only if it is hex. So `flip-*` and `background-veil` are written for the display alone, the `gauge-*` values for both.
- **Fonts**: `--font-text`, `--font-numbers`, `--font-headings` as the family in double quotes with a fallback of its kind (`ui-monospace, monospace` for numbers, `system-ui, sans-serif` for the others); a generic family (`serif`) stands alone, unquoted. The same in both schemes. `--font-view` and `--font-headings` follow `--font-text` by themselves ([Values made of other values](#values-made-of-other-values)).
- **Logo**: `--logo-image: url("…")`, in both areas.
- **Background**, in the display only: `--background-image: url("…")`, `--background-veil-layer` (the veil as a gradient of `--background-veil`), `--background-size` and `--background-repeat` from `fit` (`cover`/`no-repeat`, `contain`/`no-repeat`, `auto`/`repeat`) and `--page-bg: transparent`, so the views' roots let the image through. Never in the interface.
- An image given for one colour scheme only stands for both (`themeImage`); the theme API gives the images as the manifest has them.

`@font-face` rules: one per file of a font of the theme's own, with its address, `format()` from the file's extension (none for a `blob:`), `font-weight` and `font-style` where given, `font-display: swap`; for a bundled family the files of `slotpilot.bundled-fonts.json` with their `unicode-range`, but not for Inter and JetBrains Mono, which `fonts.css` loads on every page (`loadedOnEveryPage`). A family two slots name is declared once.

What it may write is limited, so that a theme can never put anything else into the page:

- only public colours in hex, families that match `^[\p{L}\p{N} _-]{1,60}$` (no quote, semicolon or brace can close the string), weights of 1 to 1000 and the styles `normal` and `italic`;
- only addresses that are a file of a package as the service serves it, `/api/extensions/<id>/files/<path>?v=<hex>` (a valid id, a path of up to four parts of `A-Z a-z 0-9 . _ -` none starting with a dot), or a `blob:` of the page's own origin (a draft's file not saved yet); the bundled fonts' addresses come from their table, never from a theme; everything is written in `url("…")`, which none of the allowed characters can leave;
- a family without files only if it is bundled or generic; one with files only with at least one file that may be loaded;
- whatever breaks a rule is left out, not the whole theme, so the base shows in its place.

`css.test.ts` holds each of these, also against attempts to break out of a value, and that the background layer of `app.css` is under the display alone. `validate.test.ts` runs the mirror against `schemas/examples/extension.v1.*.json` (the valid ones pass, each invalid one is refused for the reason the service gives) and keeps the handbook's table of colours (`docs/user/src/reference/theme-format.md`) in step with the list of design values.

### The background layer

`app.css` lays the background under the display's body: `:root[data-area='display'] body` has `background-color: var(--bg)` and two image layers, `var(--background-veil-layer, none)` over `var(--background-image)`, centred, fixed to the screen, sized and repeated by `--background-size` and `--background-repeat` (default `cover`, `no-repeat`).

- Without a theme with an image both layers are `none` and the page is its plain `--bg`, exactly as before. The veil is a layer of its own (not drawn from `--background-veil` directly) so that it never tints a page without an image.
- The interface has no such rule.
- The race views' roots read `--page-bg`, which a theme with an image makes transparent; the vintage board sets `--page-bg` to its paper and the lane boards to their flag for themselves and so hide the image, and the arm screen keeps `--bg`.

### No flicker

The first frame of a page already has its theme:

- `main.ts` names the area and the colour scheme on `<html>` (`prepareDocument`), then asks `GET /api/appearance` (`appearance.start()`) at the same time as `GET /api/me` (whether the setup is due) and mounts the page only when both are settled (`Promise.allSettled`).
- `start()` writes the CSS of both areas into `<style id="appearance-display">` and `<style id="appearance-interface">` in the head (`writeStyle`, made at the first write; the page's area decides which applies) before it resolves. Both have `media="screen"`, so they never print.
- It waits at most `DEADLINE_MS` (2 s). If the service fails or is slower, the page opens in the standard; an answer that comes after the deadline is applied when it comes, as a change would be.

### The live switch

`App.svelte` and `ViewPage.svelte` (and so a preset, which mounts it) pass the status's `appearance.revision` to `appearance.follow`. It loads `GET /api/appearance` again whenever the revision differs from the one shown, also when it is smaller (the service started again), once per revision while that load is on its way, and again at the next status after one that failed.

Of several loads only the newest answer is shown; a failed load keeps the look as it is. The new CSS replaces the old in the same two `<style>` elements, so the page changes colour at once.

### A view's own theme

A race view may show a theme of its own in the display, in place of the installation's: its link's `theme=<id>` or its preset's field `theme` (`ViewSettings.theme`; the colour scheme is `mode`). `appearance.showOwnTheme(id)` in `state.svelte.ts` shows it:

- **Before mounting.** For `/view/<view>?…theme=<id>`, `main.ts` asks `GET /api/themes/<id>` at the same time as the appearance and `GET /api/me`; `PresetView.svelte` loads the preset, then its theme (`openPreset`). Both wait at most `DEADLINE_MS` and open the view anyway; a late answer is shown when it comes. `ViewPage.svelte` calls it again with the same id, which changes nothing.
- **Only the display.** The theme's CSS (`appearanceCss(theme, 'display', origin)`) replaces `appearance-display` alone; `apply()` keeps writing the interface's and, while the view shows its own theme, leaves the display's style and `themes.display` (so the logo) to it. A change of the installation's choice does not touch the view.
- **The live switch.** `follow` loads the view's own theme again with every new revision, so an edited theme shows at once.
- **Fallback.** `standard` is the standard, without asking the service. A theme the service answers for with `unknown_theme` (404) or `theme_unusable` (409) gives the installation's display theme, with a note in the console; this is also what an old link's `theme=dark` does. Without an answer (network) the view keeps what it shows and tries again at the next revision.

`state.test.ts` holds each of these.

### The logo

`Logo.svelte` shows the logo of its page's area (`pageArea()`, from `data-area`) from `appearance.logo(area, scheme)`, one image per colour scheme as before, else SlotPilot's; its `alt` is the theme's name, a built-in theme's in the page's language (`themeName` in `ui/src/lib/extensions.ts`). `<Logo slotpilot />` always shows SlotPilot's: the about page and the setup of the first administrator. A theme's logo that does not load gives way to SlotPilot's. For CSS that wants the logo, it is also in `--logo-image`.

In the race views the theme's logo comes after the track's (`RaceLogo.svelte`, [views.md](views.md#the-logo)); on printouts and certificates the display theme's light logo is one link of the chain of logos ([ui.md](ui.md#printing)).

## Previews

A theme, or the layout editor's draft, is shown on the race views without a race of one's own by the sample race built into the service ([results.md](results.md#the-sample-race)): a short race on four lanes with fuel, five-light start lights, a pause and a penalty, replayed as result 0.

- `GET /api/preview/sample` (public, experimental) names its scenes with where its replay shows them: `start_lights`, `paused`, `racing` and `finished` (the winner screen), each with its `at_ms`.
- A view shows a scene with `/view/<view>?replay=0&replay_at=<at_ms>&replay_paused=on`: the display replays the sample for itself over `/ws?replay=0`, paused at that moment.
- The sample names nobody of the database and shows no track logo; its lanes have the replay's own colours (`LANE_COLORS` in `replay.rs`), so a preview looks the same on every installation.

### The preview frame

`ui/src/PreviewFrame.svelte` shows a real page in an iframe: loaded at the size it is made for and scaled down by CSS to the width of its box, at most `height` (default 360) CSS pixels high. It is a piece of its own, not the view chooser's sketch of a design (`views/DesignPreview.svelte`). What it loads is in `ui/src/lib/preview.ts`, a pure module tested in `preview.test.ts`:

- `PreviewTarget`: `{area: 'display', view, scene, shape?}` (`view` the id of a race view of the directory, [views.md](views.md#who-reads-the-directory); `scene` a `PreviewScene` of the sample, `null` for live; `shape` the screen's shape when it is not the view's own, for the variants of a layout's draft) or `{area: 'interface'}`.
- `previewUrl(target, mode)`: a scene `/view/<view>?preview=1&replay=0&replay_at=<at_ms>&replay_paused=on&mode=<mode>`, live `/view/<view>?preview=1&mode=<mode>` (the path from `viewPath`), the interface `/design-sample?mode=<mode>`. `sampleScenes(sample)` gives the scenes of `GET /api/preview/sample` this UI knows, in the replay's order.
- `previewSize(target)`: a race view by the target's `shape`, else by the `shape` of its entry (`wide` 1920 × 1080 for the big screens, `tall` 1080 × 1920 for the timing tower, `phone` 390 × 844), the interface 1280 × 800; `previewScale(size, box)` fits it into the box, keeping its shape, never above 1.

Its props: `target`, `mode` (`light` or `dark`), `theme` (a `Theme`, `null` for the standard, left out for the installation's look), `title` (the frame's accessible name) and `height`; for the layout editor also `layout` (the draft to draw), `onblocks` (told what the frame measured of it) and `overlay`, a snippet laid over the page inside the scaled box and given the scale (CSS pixels on the screen per CSS pixel of the page), the editor's drag layer.

### A race view as a preview

The frame has the cookie of whoever is logged in, on the extensions page an administrator. Without care, Enter in a preview would start a race, and the chaos button calls chaos even without a login. So `preview=1` (`parseRoute` gives `preview: true`; it is no view setting, never in a preset or a view's own link) makes `ViewPage.svelte` act on nothing, through the rules in `ui/src/lib/views/preview.ts`, which `preview.test.ts` holds path by path with race control logged in:

- no login (`viewRole`): no race control's buttons (`viewShowsCommands`), no phone buttons, no replay bar of race control;
- no keys (`viewKeyAction`: Enter, Space, Esc and the arrows give nothing) and no swipes (`viewSwipe`);
- no chaos (`mayPressChaos`), on the chaos button and the phone, and no arm screen;
- no sound (`soundAtStart`, `speaks`, `mayArm`): no question about it, no tones, no announcements, no alarm of a lost connection;
- no slide show (`viewShowsSlideshow`);
- no screen kept on (`keepsAwake`): no wake lock and no silent video for the page around the frame;
- the link stays as it is (`viewLink`), also while its own replay moves, and also when it names its view by an older name (`openedLink`);
- no menu, no replay notice and no replay bar; the phone shows all lanes (or those of its link) and offers no choice of lanes; it answers no latency probes (`connection.display` is `null`).

Only a preview opens the view `slotpilot-layout-draft` (`LAYOUT_DRAFT_VIEW` of `ui/src/lib/views/viewIds.ts`; `parseRoute` takes it only with `preview=1`, without it the address shows the chooser; it has the prefix of what is built in, so no package can take it). It draws the draft the layout editor sends (`drawsLayoutDraft` of `lib/views/preview.ts`; [Previews of other extensions](#previews-of-other-extensions)).

### The sample page

`/design-sample` (`parseRoute` gives `page: 'design-sample'` with the link's `mode`; `areaOf` puts it in the interface) is `ui/src/DesignSamplePage.svelte`, mounted by `main.ts` without a login and without the app of race control. It acts on nothing and has no handbook link.

It shows the typical pieces of the interface with sample data, made of the global classes and components the real pages use:

- `Logo`, state badges and `StatusDot`;
- buttons primary, plain, danger, disabled, small and icon-only, `a.button` and a text link;
- a form with an invalid field and its error, a select and a checkbox;
- `Tabs` and a `.table-frame` of lap times with `.lane-dot` in the colours of the best times;
- `.success`, `.error` and `.warning`, and a panel with `dl.facts`, a `fieldset` and a lane choice with `.lane-swatch`.

When the interface gets a new kind of piece, it is added here, so the preview shows how themes look on it.

### The messages

A theme to show, also a draft not saved yet, goes into the frame as a message (`window.postMessage`), so a preview changes without loading again:

| From | To | Message |
|---|---|---|
| the page in the frame, once it listens | the page around it (`parent`) | `{type: 'slotpilot.preview.ready', area}` |
| the page around it | the frame (`iframe.contentWindow`) | `{type: 'slotpilot.preview.theme', area, theme}` |

`theme` is a `Theme` as `GET /api/themes/<id>` gives it, or `null` for the standard. `themeMessage(area, theme)` builds the message as plain data (a copy, so a reactive object can be posted).

- **Origin and window.** Both sides post with the target origin of their own page and take a message only from their own origin and from the window they expect: the frame from its `parent` (`receivedTheme`), the page around it from its frame's `contentWindow` (`isReady`), and only for the area shown.
- **The theme checked.** The frame also checks the theme (`previewTheme`): the shape of a `Theme`, colours and families by the rules of the service (`themeProblems`), weights and styles, and every file at an address the CSS generator may load (`isAllowedUrl`: a package's file, or a `blob:` of the page's own origin, so an editor can show files not uploaded yet). Whatever fails is ignored.

In the frame, `listenForThemes(area, show)` listens and then sends `ready`; it does nothing in a page that is not in a frame. `ViewPage.svelte` (with `preview=1`) and `DesignSamplePage.svelte` pass what they take to `appearance.showPreview(area, theme)` (`state.svelte.ts`): it writes the area's style and logo, and from then on no load of the look (`follow`, a new revision) or of a view's own theme replaces it. `appearance.previews` counts the themes taken, so what reads the theme's colours (the rain) reads them again.

`PreviewFrame` keeps the frame hidden until it says `ready` (at most 3 s), sends `theme` then and again at each change; going back to no theme (the installation's) loads the frame anew. A change of target or colour scheme loads another address.

### Previews of other extensions

The frame, the size and scale, the preview mode of the race views, the sample page and the handshake are not bound to themes. Another kind of extension that changes how a page of the app looks previews the same way: a `PreviewTarget` and size for its page, a message type of its own beside `slotpilot.preview.theme` with the same rules (own origin, expected window, the content checked as the service checks it before it is applied), and the page in the frame acting on nothing.

The layout editor does so ([ui.md](ui.md#the-layout-editor)). Its frame opens `/view/slotpilot-layout-draft?preview=1` at the size of the variant edited (`shape`), at a scene of the sample race or live, and two messages go beside the theme's:

| From | To | Message |
|---|---|---|
| the page around it | the frame | `{type: 'slotpilot.preview.layout', layout}` |
| the frame | the page around it | `{type: 'slotpilot.preview.blocks', measure}` |

- `layout` is the draft as a `LayoutDetail` (`previewDetail` of `lib/layoutEditor.ts`: id `draft`, the layout, the files at the service's addresses or at `blob:` ones of the editor's images not saved yet).
  - `PreviewFrame` sends it (`layoutMessage`) once the frame says `ready` (`listenForLayouts` says it too, so it does not matter which listener comes first) and at each change; a draft that breaks a rule is not sent, so the frame keeps the last one that kept them.
  - The frame takes it only from its `parent` of its own origin and only when it keeps the rules (`receivedLayout`, `previewLayout`: the shape of a `LayoutDetail`, its layout by `readLayout`, every file at an address `isAllowedUrl` allows).
- `ViewPage.svelte` draws the draft with an entry of its own (`layoutDraftEntry` of `lib/views/directory.ts`, in no list: what its blocks let it do, `layoutCapabilities`, as a package's layout has it; rain and ghost follow it too) and one module (`layoutDraftModule` of `views/builtinViews.ts`) whose `LayoutView` follows the draft, so a block moved or changed stays mounted. Until the first draft comes it draws nothing.
- `measure` is what `LayoutView` measured of its grid (its prop `onmeasure`, which only the draft's module gives): the variant drawn, where each column and row starts and ends and the frame of each block's field, all in CSS pixels of the page (a `PreviewMeasure`).
  - It reads the tracks as the browser resolved them (`getComputedStyle(grid).gridTemplateColumns`, read by `trackSpans` with the padding and the gap), so rows and columns that fit their content have their real size.
  - It measures once the grid is drawn, after each change of the draft and whenever the grid or a field changes size (`ResizeObserver`), and sends it with `sendBlocks`.
  - The page around takes it only from its frame of its own origin and only in its shape (`receivedMeasure`, `previewMeasure`) and hands it to `onblocks`.

The editor's drag layer lies over the frame (`overlay`), so the page in the frame never gets a pointer; the layer turns the pointer's place into CSS pixels of the page by the scale.

Certificate designs do not use the frame. Their editor drags and resizes fields on the page, which needs the page in the same document, and a certificate has neither an area nor a theme. So the editor draws the draft right on its own page with `certificates/OwnDesign.svelte`, the piece the print view draws with, and the preview is what prints.

What it takes from the frame's way is the idea of sample data (`sampleCertificate`), the scaling of a page in mm (as `CertificatePrint` does) and the rules for `blob:` addresses: only of the page's own origin (`isAllowedUrl`), owned by the editor and released when they are no longer needed (see [ui.md](ui.md#editing-certificate-designs)).
