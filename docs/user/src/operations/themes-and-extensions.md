# Themes and extensions

This page shows what a theme changes, which themes come with SlotPilot, and how to add a theme of your own and choose it.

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

## Choosing a theme

Administrators choose the theme of each area with the API: `PUT /api/settings/appearance` with the id of a theme per area, e.g.

```json
{ "display": "slotpilot-neon", "interface": null }
```

`null` or `standard` is the standard look. The ids of the themes are listed by `GET /api/themes`: `slotpilot-neon`, `slotpilot-scanner` and `slotpilot-masters-of-the-circuit` for those that come with SlotPilot. See [API](../reference/api.md) for how to send a request with an API token.

Every open page takes the new look at once: race control, the race views on the screens and the phones, without reloading.

If the chosen theme is deleted, or has a problem, the area shows the standard look until the theme is back and works.

## Adding a theme by hand

A theme is a folder (see [Theme format](../reference/theme-format.md)). To add one:

1. Open the [data folder](installation.md#where-the-data-is). If it has no folder `extensions` yet, make one.
2. Copy the theme's folder into `extensions`. Its name must be the theme's id, as in its `extension.json`: `extensions/club-colours/extension.json`.
3. Choose the theme as above. `GET /api/themes` lists it; if it has a problem, the list says which (`problem`), and the theme cannot be chosen until you fix it.

To change a theme by hand, edit its files in the folder. A page shows the change when it loads again (reload it in the browser): changes by hand do not reach the open pages by themselves, unlike a new choice.

Do not put other files into the theme's folder: anything that is not a font, an image or a text (such as `.js` or `.css`) keeps the theme from loading.

The themes in `extensions` are part of every [backup](backup-and-restore.md). Restoring a backup from before themes removes them.
