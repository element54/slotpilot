# Design values, themes and extension packages

How the UI's look is named so that it can be changed: the design values every page is drawn with, the areas they are defined for, and the fonts shipped with the UI. Themes, which set the public values, and the packages that carry them build on this.

Where it lives:

- `schemas/slotpilot.design-values.json`: the list of design values with their base values;
- `schemas/slotpilot.bundled-fonts.json`: the fonts shipped under `/fonts/`;
- `ui/src/app.css`: the base values themselves, the stylesheet every page loads;
- `ui/src/lib/designValues.ts` and `ui/src/lib/bundledFonts.ts`: both lists for the UI, typed, with a check of each file; their tests hold the lists, `app.css`, the font stylesheets and the font files in step.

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
