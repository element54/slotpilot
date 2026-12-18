# Themes and extensions

This page shows what a theme changes, which themes come with SlotPilot, how to choose one per area on the Extensions page, how to import, export and delete themes, and how to add one by hand.

## What a theme changes

A theme gives SlotPilot another look: its colours in the light and the dark colour scheme, its fonts, a logo and, on the race views, a background image. It changes nothing else: not the race, not the lanes' colours (those belong to the track profile), not the track logo of the track profile, and not what is printed.

SlotPilot has two areas, each with a theme of its own:

- **Display**: the race views and what covers them, such as the slide show and the winner screen;
- **Interface**: every other page: race control, the admin pages, the results, the guests' sign-up and the page that builds links to race views.

So the screens in the room can have a dramatic look while race control stays plain, or the other way round.

In detail:

- **Colours**: backgrounds, text, the accent, the badges of running and paused races, lap times, fuel, the dials of the sport and chronograph views and the sport view's flip digits. Position 1 in the race views may get a colour of its own.
- **Fonts**: the text, the numbers (times, laps, positions) and the headings.
- **Logo**: in place of the SlotPilot logo in the head of race control and of the race views. The about page and the setup of the first administrator always show SlotPilot's.
- **Background image**: only on the race views, under a veil that keeps them readable. The vintage view keeps its paper and brass and shows no background image; it takes the theme's fonts and logo.

Each colour scheme can have its own colours, logo and background. Which colour scheme a screen shows stays its own choice, as before (the switch in the side menu, a race view's link, or the system's setting).

## Themes that come with SlotPilot

| Theme | Look |
|---|---|
| Standard | SlotPilot's own look, in light and dark; what every area shows until you choose a theme |
| Neon | near-black blue with glowing cyan and magenta, a grid of light and light trails |
| Scanner | deep black with a red scanner light, amber accents, chrome greys and narrow type |
| Masters of the Circuit | a dusky violet night with gold and orange glow, a rock fortress, serif headings |

They come with the program and are updated with it. You can choose them, but not change or delete them; they are not in a backup either, since every installation has them.

## The extensions page

Administrators manage themes and other extensions under **Admin** → **Extensions** (`/extensions`). The page has, from the top:

- the version of the extension interface this SlotPilot loads packages for;
- **Upload package …**, to add a package as a ZIP file (see [Importing and exporting](#importing-and-exporting));
- **Other packages**, only when there are some (see [Other packages](#other-packages));
- a tab per kind of extension this version loads; for now **Themes** (`/extensions/themes`).

![The Extensions page: the Upload package button, the other packages (a layout this version does not load and a folder without a manifest), and the Themes tab with the theme per area and the list of themes, one of them with a problem.](../images/operations/extensions.png)

## Choosing a theme

On the **Themes** tab, **Theme per area** has a choice for the **Display** and one for the **Interface**: **Standard**, the themes that come with SlotPilot, and your own themes that have no problem. **Save** applies it.

Every open page takes the new look at once: race control, the race views on the screens and the phones, without reloading.

A race view's link or a preset can still choose a display theme of its own, for one screen (see [Display settings](../race-control/race-views.md#display-settings)).

If the chosen theme is deleted by hand, or has a problem, the area shows the standard look until the theme is back and works. The tab then warns, naming the theme, and the choice shows **Standard**, which is what applies.

Below the choice, **Preview** shows each area with the theme chosen above, already before you save it, in the colour scheme you pick for it:

- **Display**: a race view (the designs with lanes) at a **Scene** of a sample race that comes with SlotPilot (**Start lights**, **Racing**, **Paused**, **Finish**), the same on every installation, or **Live**, with the race as it is now;
- **Interface**: a sample page with the typical parts of the interface: buttons, a form, tabs, a table of lap times with the colours of the best times, messages and the logo.

The previews show the real pages, made smaller. Keys, clicks and swipes in a preview do nothing: Enter there does not start a race, and the chaos button calls no chaos, although you are logged in.

Below the previews, the list shows every theme:

- **Standard** marked as the default, the themes that come with SlotPilot as built in;
- **Used by**: the areas that have it chosen;
- **State**: for a theme with a problem, what is wrong and in which file or value; such a theme cannot be chosen until you fix it;
- the buttons: open a race view with the theme in a new tab (the TV big screen), export it, and delete it.

Deleting asks first and names the areas that use the theme; those areas show the standard look afterwards. The standard and the themes that come with SlotPilot cannot be deleted.

## Importing and exporting

A theme travels as a ZIP file of its folder (see [Theme format](../reference/theme-format.md)).

- **Export** gives that ZIP file of any theme, also of those that come with SlotPilot (named without `slotpilot-`, e.g. `neon.zip`). **Standard** exports as a full template with every value of the standard look, under the id `my-theme`: a start for a theme of your own.
- **Upload package …** takes such a ZIP file. If a package with the same id is there already, the page asks before it replaces it; areas that have it chosen keep it and show the new one at once.

If SlotPilot refuses a package, the page says why: what rule it breaks (for example a file that no package may hold, such as a script, or a colour that is not in hex), and the file and value where it found the problem. The reasons are listed under [extension_invalid](../reference/errors.md#extension_invalid). A ZIP file must stay below 20 MiB, and 50 MiB unpacked.

The themes that come with SlotPilot cannot be replaced by an upload: their ids belong to SlotPilot. To change one, export it, change its id and name, and upload it as your own.

## Other packages

**Other packages** lists the packages in the data folder that are no theme SlotPilot can offer:

- packages of a kind this version does not load yet (layouts, plugins, certificates); uploading one is refused, but a package copied in by hand shows here;
- folders SlotPilot cannot read as a package, for example without an `extension.json`.

Each shows its kind, version, interface version, size and why it is not loaded, with buttons to export and delete it. They do nothing while they are there.

## Adding a theme by hand

A theme is a folder (see [Theme format](../reference/theme-format.md)). To add one:

1. Open the [data folder](installation.md#where-the-data-is). If it has no folder `extensions` yet, make one.
2. Copy the theme's folder into `extensions`. Its name must be the theme's id, as in its `extension.json`: `extensions/club-colours/extension.json`.
3. Reload the **Extensions** page and choose the theme as above. If it has a problem, the list of themes says which, and the theme cannot be chosen until you fix it.

To change a theme by hand, edit its files in the folder. A page shows the change when it loads again (reload it in the browser): changes by hand do not reach the open pages by themselves, unlike a new choice.

Do not put other files into the theme's folder: anything that is not a font, an image or a text (such as `.js` or `.css`) keeps the theme from loading.

The themes in `extensions` are part of every [backup](backup-and-restore.md). Restoring a backup from before themes removes them.
