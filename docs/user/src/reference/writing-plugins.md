# Writing plugins

This page is for club members who want to write a plugin of their own: a race view or a block for layouts, in JavaScript. You need a little JavaScript (functions, modules, the elements of a web page), a text editor and a SlotPilot to try it on; the [simulator](../getting-started/first-race.md) does fine, no track needed.

The page follows an example from start to end, the plugin [`board-view`](https://github.com/element54/slotpilot/tree/main/examples/plugins/board-view) in SlotPilot's repository. What every key of the manifest may hold is in [Plugin format](plugin-format.md); how an administrator installs a plugin and reads its log is in [Plugins](../operations/plugins.md).

## What a plugin can do, and what not yet

In this version a plugin **shows** things. It can bring:

- **race views**, which stand on **Set up a display** under **Plugins** and go on displays, into presets and into the slide show like those that come with SlotPilot;
- **blocks**, which a layout places on its grid beside the race clock or the standings (see [Own race views](../race-control/own-layouts.md));
- **settings** of its own, for the plugin as a whole, for each view and for each block.

Its views and blocks get the same live data of the race, the same colours and fonts of the theme and the same race events as those that come with SlotPilot.

A plugin cannot do more yet. These come in a later version:

- **connections to other programs and devices**: sending a message to a webhook or a chat service, switching lights in a home automation system, colouring an LED strip of WLED when the race starts;
- **commands**: pausing the race, calling chaos, giving a penalty;
- **race formats of its own**;
- code that runs in the SlotPilot service rather than in the browser, and secret settings such as a password.

Until then, write a small program of your own for connections: it reads the race over SlotPilot's [API](api.md) (the live data over its WebSocket) and logs in with an [API token](../operations/users-and-tokens.md#api-tokens), with the role it needs to give commands.

## The example

The example is a lap board: a race view with the club's name, the race clock, a row per lane with its laps, last and best lap, and the latest race event. Its block shows the latest race event in a strip, and the club's name when nothing has happened for a while.

![The example plugin's race view, the lap board, during a race in the dark colour scheme: the club's name as a heading, the race clock, a row per lane with its place, driver, laps, last and best lap, the leader's row highlighted, and the latest race event below.](../images/operations/plugin-board-view.png)

![A layout with the example plugin's block, light colour scheme: SlotPilot's blocks of the standings, the race clock and the laps, and along the bottom the plugin's strip with the latest race event, a personal best, and the race clock.](../images/operations/plugin-news-block.png)

Its folder:

```text
board-view/
├── extension.json     the manifest: what the plugin brings
└── web/
    ├── board.js       the view
    ├── news.js        the block
    ├── shared.js      what both use
    └── board.css      their look
```

**To try it**, download the folder, pack it into a ZIP file, upload it on the **Installed** tab of **Admin** → **Appearance & output** → **Extensions** and approve its plugins (see [Installing a plugin](../operations/plugins.md#installing-a-plugin)). The lap board is then on **Set up a display** under **Plugins**, and the block **Latest event** in the palette of the layout editor.

## The manifest

`extension.json` says what the package is and what its plugin brings; a package lists its plugins under `plugins`, here one, `board`:

```json
{
  "format": "slotpilot.extension",
  "api": 1,
  "id": "board-view",
  "name": "Board view",
  "version": "1.0.0",
  "author": "The SlotPilot contributors",
  "license": "MIT",
  "description": "An example plugin: a lap board as a race view, and a block with the latest race event.",
  "plugins": [
    {
      "id": "board",
      "name": "Board view",
      "settings": [
        {
          "type": "text",
          "key": "club",
          "label": { "en": "Club name", "de": "Vereinsname" },
          "default": "Slot club",
          "max_length": 40
        }
      ],
      "views": [
        {
          "title": { "en": "Lap board", "de": "Rundentafel" },
          "note": { "en": "An example plugin's view", "de": "Ansicht eines Beispiel-Plugins" },
          "module": "web/board.js",
          "lanes": true,
          "settings": [
            {
              "type": "number",
              "key": "rows",
              "label": { "en": "Rows", "de": "Zeilen" },
              "default": 8,
              "min": 1,
              "max": 8
            },
            {
              "type": "switch",
              "key": "best",
              "label": { "en": "Best laps", "de": "Beste Runden" },
              "default": true
            }
          ]
        }
      ],
      "blocks": [
        {
          "name": "news",
          "title": { "en": "Latest event", "de": "Letztes Ereignis" },
          "note": { "en": "An example plugin's block", "de": "Baustein eines Beispiel-Plugins" },
          "module": "web/news.js",
          "size": {
            "min": [3, 1],
            "preferred": [6, 1]
          },
          "lanes": true,
          "settings": [
            {
              "type": "switch",
              "key": "clock",
              "label": { "en": "Race clock", "de": "Rennuhr" },
              "default": true
            }
          ]
        }
      ]
    }
  ]
}
```

- The package's `id` is the folder's name, in lower case; the plugin's `id` within the package is `board`. Together they name everything of the plugin, `board-view/board`: the view without a `name` has it as its own id (`/view/board-view/board`), and the block is `board-view/board.news` in a layout.
- `api` is the version of SlotPilot's interface the plugin is written for: `1` (see [Versions](#versions)). Your own `version` is up to you; raise it with every change you hand on.
- The plugin's `settings` are its own settings, which an administrator fills in on the **Plugins** tab; the views' and the blocks' `settings` are given per display and per layout (see [Settings](#settings)).
- `module` names the JavaScript file that draws a view or a block. `lanes: true` says that it shows lanes: a display's lane choice then applies to it, and it hears the race events.
- `size` is the field a block needs on a layout's grid, in cells, `[columns, rows]`: at least `min`, and `preferred` when it is placed.
- Texts can be one for every language or one per language (`{"en": …, "de": …}`).

## The type file

SlotPilot describes what a view and a block are given, and the race data they read, in a type file for TypeScript. You do not need to write TypeScript: an editor that knows TypeScript reads the file and then completes and checks your JavaScript as you type. Most editors for programming do.

1. Download the file from your SlotPilot: `/slotpilot-plugin.d.ts` at its address, for example `http://192.168.1.20:8080/slotpilot-plugin.d.ts`. It is the file of that SlotPilot's version.
2. Save it **beside** your plugin's folder, not in it: a plugin may not hold `.ts` files.
3. Beside it, make a file `jsconfig.json` that tells the editor where the types are:

   ```json
   { "compilerOptions": { "checkJs": true, "module": "esnext", "moduleResolution": "bundler",
                          "paths": { "slotpilot-plugin": ["./slotpilot-plugin.d.ts"] } } }
   ```

4. Start each module with `// @ts-check`, and name the types you use in a comment:

   ```js
   // @ts-check
   /** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */
   ```

Your folders then look like this:

```text
my-plugins/
├── jsconfig.json
├── slotpilot-plugin.d.ts
└── board-view/
    ├── extension.json
    └── web/ …
```

None of this reaches the browser: the comments are no import. With TypeScript installed, `tsc -p jsconfig.json --noEmit` in `my-plugins` checks every module at once. Download the type file again after an update of SlotPilot: a newer one may describe more.

## A view

A view is a JavaScript module that exports a function `mount`. SlotPilot calls it when a display shows the view, with an element to draw in (`target`) and everything the view is given (`view`). `mount` returns an object with a function `unmount`, which SlotPilot calls when the view goes away. The smallest view, a race clock:

```js
// @ts-check
/** @import { ViewApi, ViewHandle } from 'slotpilot-plugin' */

/**
 * @param {HTMLElement} target
 * @param {ViewApi} view
 * @returns {ViewHandle}
 */
export function mount(target, view) {
  const clock = target.ownerDocument.createElement('div');
  target.append(clock);

  const draw = () => {
    clock.textContent = view.format.raceClock(view.snapshot.elapsed_ms);
  };
  draw();
  const stop = view.subscribe(draw);

  return {
    unmount() {
      stop();
      clock.remove();
    },
  };
}
```

- **`view.snapshot`** is the race as it stands: its state, the race clock (`elapsed_ms`, and whether it runs now, `race_clock_running`), the track with its lanes and drivers, and `standings`, one per lane in the order of the race, with laps, last and best lap, gap, fuel and more. The type file lists every field (`Snapshot`, `Standing`).
- **`view.subscribe(draw)`** calls `draw` after every change: a new lap, a new snapshot of the race, another theme, other lanes chosen. It gives back the function that stops it. Draw everything from `view` again in it; that is quick enough.
- **`view.lanes.shown`** are the lanes this display shows (counted from 0), as its lane choice says. `view.lanes.canChoose` and `view.lanes.choose()` open that choice, for a view on a driver's phone.
- **`view.format`** writes as SlotPilot's views write: `lapTime(ms)` (`4.000`, `1:04.321`, `–` for none), `raceClock(ms)` (`02:21.4`) and `laneName(lane)` (the driver, else the lane's name, else `Lane 2`), in the display's language.
- **`view.area`** is the size of the view, today the whole window: a view fills `100vw` × `100vh`.
- **`view.source`** says where the data comes from: `live` (the race), `replay` (a saved run played on the displays) or `sample` (the made-up race of a preview, for example on **Set up a display**). `view.preview` is `true` in a preview.

The example's view, `web/board.js`, works the same way with more on it: it makes its elements, draws the rows of the lanes shown in `draw`, and keeps them up to date with `subscribe`.

Make elements with `target.ownerDocument.createElement`, not `document.createElement`: a preview draws the view in a frame of its own, with a document of its own.

SlotPilot may unmount a view and mount it again at any time: when a winner screen covers it, when the slide show moves on, when a display chooses another view. `mount` must therefore work again after `unmount` (see [Cleaning up](#cleaning-up)).

## A block

A block is a module too, with the same `mount`, but it draws into a field of a layout. The example's block, `web/news.js`, exports an object with `mount` as its default export, which works as well as a named `mount`:

```js
// @ts-check
/** @import { BlockApi, BlockModule } from 'slotpilot-plugin' */

/** @type {BlockModule} */
export default {
  /**
   * @param {HTMLElement} target
   * @param {BlockApi} block
   */
  mount(target, block) {
    // … as a view …
  },
};
```

A block gets all a view gets, and besides:

- **`block.area`**: the size of its field, in CSS pixels, not the window's;
- **`block.unit`**: how many CSS pixels one pixel of the layout's design is. A layout is laid out for a screen of a fixed size (1600 × 900 across) and scaled to the real one; the field has the unit as the CSS variable `--v` too, so `font-size: calc(32 * var(--v))` grows and shrinks with the screen;
- **`block.options`**: its settings as the layout gives them.

Let the block fill its field (`width: 100%; height: 100%`) and fit what it shows into it. The example hides its race clock in a narrow field:

```js
root.classList.toggle('narrow', block.area.width < 320 * block.unit);
```

## Settings

A plugin has settings in three places:

| Where | Described in the manifest | Filled in | Read in the code |
|---|---|---|---|
| the plugin | the plugin's `settings` | by an administrator on the **Plugins** tab | `view.plugin.settings.club` |
| a view | the view's `settings` | per display, on **Set up a display**, and kept in its link and preset | `view.options.rows` |
| a block | the block's `settings` | per layout, in the layout editor | `block.options.clock` |

Each value is the one given, or else the field's `default`; a field with neither is missing. Settings are texts, numbers, choices, switches and, for views and blocks, colours (see [Settings](plugin-format.md#settings)). The example's view:

```js
club.textContent = String(view.plugin?.settings.club ?? '');
const best = view.options.best !== false;
const rows = Number(view.options.rows ?? 8);
```

Every display gets the settings with the plugin, so a setting must not hold a password or anything else secret.

## Race events

Views and blocks with `lanes: true` hear the race events of their lanes and of the race: a lap, a fastest lap, a lead change, a penalty, the final lap, the end of the race. `view.onAnnouncement(listener)` calls the listener with each as it comes:

- `event`: what happened, with `event.kind` (such as `fastest_lap`) and the values of its kind (such as `lane` and `time_ms`); the type file lists them all (`Announcement`);
- `text`: the text a race view shows for it in its log, in the display's language, such as "Personal best: Elena Ricci, 3.265", or `null` for events without one, such as each lap;
- `at_ms`: the race clock when it came.

Like `subscribe`, it gives back the function that stops it. The example shows the latest text for 10 s:

```js
const hear = view.onAnnouncement((announcement) => {
  if (announcement.text === null) return;
  news.textContent = announcement.text;
  if (fading !== null) clearTimeout(fading);
  fading = setTimeout(() => {
    fading = null;
    news.textContent = '';
  }, EVENT_SHOWN_MS);
});
```

`view.log` holds the latest events with a text, newest first, as the log of the TV big screen shows them.

## Colours and fonts of the theme

A plugin's view looks right in every theme if it takes its colours and fonts from the theme's design values (see [Theme format](theme-format.md#colours)):

- **In the stylesheet**, as CSS variables: `var(--bg)` for the background, `var(--surface)` for panels, `var(--fg)` for text, `var(--muted)`, `var(--border)`, `var(--accent)`, `var(--fastest)`, `var(--personal-best)` and the others of the table, and the fonts `var(--font-text)`, `var(--font-numbers)` and `var(--font-headings)`.
- **In the code**, with `view.look.value(name)`, the value as it is now, such as `view.look.value('accent')`, or `null` when the theme has none: `leader`, the colour of position 1, is set only by some themes. `view.look.revision` changes whenever the colours may have changed (another colour scheme, another theme), so read the values again only then:

  ```js
  if (look !== view.look.revision) {
    look = view.look.revision;
    applyLook(root, view);
  }
  ```

- `view.look.scheme` is `light` or `dark`, and `view.look.language` the display's language.
- `view.look.logo` and `view.look.trackLogo` are the addresses of the theme's and the track's logo (`null` for SlotPilot's, and for no track logo or one the display hides). `view.look.shownLogo` is the one logo the views built in show: the track's, else the theme's, else SlotPilot's for the colour scheme; `null` when the display hides its logo. Should it not load, fall back to `view.look.logo`, then SlotPilot's (`/logo-light.svg`, `/logo-dark.svg`).

Start the name of every class and CSS variable of your own with the plugin's id (`board-view-row`, `--board-view-accent`): a view shares the page with SlotPilot's own, so a class named `row` could change what SlotPilot draws.

## Stylesheets and other files

A module loads the other files of its plugin by their place beside it:

- **other modules**: `import { element } from './shared.js';`
- **a stylesheet**: a `<link>` with the address `new URL('./board.css', import.meta.url).href`, put into the view's own element, so that it goes with it;
- **images, sounds and data**: the same way, `new URL('../images/car.png', import.meta.url).href`, or `fetch(new URL('../data/tracks.json', import.meta.url))` for data.

Every address of a plugin's files names the version of its code, so a display never mixes an old file with a new one.

## Cleaning up

`unmount` takes away all the view or block added, and ends all it started:

- the function `subscribe` gave back, and the one `onAnnouncement` gave back;
- every timer (`clearTimeout`, `clearInterval`);
- every element, the stylesheet's `<link>` included.

The example's view:

```js
return {
  unmount() {
    stop();
    hear();
    if (fading !== null) clearTimeout(fading);
    root.remove();
  },
};
```

A display runs all evening and changes its views many times. What a view leaves behind piles up and makes the display slower with every change, or draws on top of the next view. SlotPilot ends the listeners of `subscribe` and `onAnnouncement` a view or block forgot when it unmounts it, but not its timers or elements.

## Versions

`api: 1` in the manifest is the version of SlotPilot's interface for plugins. It rises only with a change that would break plugins, and a plugin loads only on a SlotPilot of its version; `view.api` tells it too.

What SlotPilot adds to the interface keeps the version. Each addition gets a name, a **feature**:

- `view.has(name)` says whether this SlotPilot has it, so a plugin can use it where it is and do without elsewhere;
- a plugin that cannot do without names it in `features` in its manifest, and a SlotPilot without it does not load the plugin and says why.

Version 1 is the first, so there are no features yet. The head of the type file lists those of its version.

## What a plugin may not do

- **Talk to other sites.** The pages of SlotPilot let in only what comes from SlotPilot itself. A module cannot load code, images or fonts from the internet, nor send anything to another address: bring every file in the plugin. For connections to other programs, see [What a plugin can do, and what not yet](#what-a-plugin-can-do-and-what-not-yet).
- **Run code from text.** `eval`, `new Function` and scripts written into the page (a `<script>` element, an `onclick="…"` attribute) are refused by the browser. Set handlers with `addEventListener`. Styles in the page are fine (`element.style`, a `<style>` element).
- **Give commands.** A view only shows. The interface has no commands, and a plugin must not call SlotPilot's API on its own: its code runs with the login of whoever looks at it, and an administrator who installs a plugin trusts it not to.
- **Hold other files.** A plugin holds JavaScript modules (`.js`, `.mjs`), stylesheets, images, fonts, sounds and data (`.json`), up to a size each (see [The folder](plugin-format.md#the-folder)); no `.ts`, `.html` or `.wasm`.

## When something goes wrong

When a module cannot be loaded, has no `mount`, takes longer than 5 s to load, or throws in `mount` or `unmount`, the display goes on: a view says that it cannot be shown, a block leaves its field empty.

The error goes into the **plugin's log**, with the file and the line where it happened, when an administrator is logged in on that display. So, to find a mistake:

1. Log in as an administrator in your browser and open the view, or a layout with the block.
2. Open **Admin** → **Appearance & output** → **Extensions**, the **Plugins** tab, and click the log button of the plugin (see [The log](../operations/plugins.md#the-log)).
3. The browser's developer tools (usually opened with **F12**) show the error in their console too, with the whole way the code took to it.

While you work on a plugin, you need not upload it after each change: copy its folder into `extensions` in the [data folder](../operations/installation.md#where-the-data-is), approve its plugins once (see [Approving a package's plugins](../operations/plugins.md#approving-a-packages-plugins)), then change its files there and reload the page in the browser. Open displays keep the old code until they are reloaded. Pack it into a ZIP file once it is done, to hand it on.
