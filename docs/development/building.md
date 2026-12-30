# Building

How to make release builds: the service with the browser UI and the handbook inside, the tray, the packages for each system and the online docs. For a development setup, see [getting-started.md](getting-started.md); for tagging and publishing a release, see [releasing.md](releasing.md).

## What a release build carries

A release build of the service (`slotpilot-server`) is a single program with everything it serves inside:

- the browser UI from `ui/dist/`,
- the handbook from `docs/user/book/`, served at `/docs`,
- Swagger UI for `/api/docs`,
- the licences of all third-party parts, for the about page (`/about`).

A debug build reads the UI and the handbook from disk at run time instead. A release build embeds them at compile time, so they must exist **before** `cargo build --release`.

## Build order

Build the UI and the handbook first, then the programs. From the repository root:

```sh
pnpm --dir ui install --frozen-lockfile
pnpm --dir ui build                          # into ui/dist/
packaging/check-mdbook.sh                    # the mdbook on the path is 0.5.4
mdbook build docs/user                       # into docs/user/book/
cargo build --release -p slotpilot-server    # target/release/slotpilot-server
cargo build --release -p slotpilot-tray      # target/release/slotpilot-tray
```

The service's build script (`crates/slotpilot-server/build.rs`) watches `ui/dist/` and `docs/user/book/`, so a new UI or handbook build makes Cargo rebuild the service. When one of them is missing, a release build still succeeds, but warns:

```text
warning: no UI in ui/dist: this binary will not contain the browser UI; run `pnpm --dir ui build` first, or set SLOTPILOT_UI_DIR when starting it
warning: no handbook in docs/user/book: this binary will not contain the user handbook; run `mdbook build docs/user` first, or set SLOTPILOT_DOCS_DIR when starting it
```

Take these warnings seriously. Such a binary answers every page with a hint on how to build the missing part. `SLOTPILOT_UI_DIR` and `SLOTPILOT_DOCS_DIR` can point a binary at a folder to serve instead, which also helps to try another UI build without rebuilding the service.

## The type file for plugins

The UI carries `ui/public/slotpilot-plugin.d.ts`, the TypeScript types of what the code of a plugin is given, which every SlotPilot serves at `/slotpilot-plugin.d.ts` for the editors of plugins' authors ([plugins.md](plugins.md#the-type-file)). `pnpm build` copies it as it is; it is checked in, and made from the UI's code by:

```sh
pnpm --dir ui gen:plugin-types   # writes ui/public/slotpilot-plugin.d.ts
```

Run it after a change to the interface of views and blocks or, after `pnpm gen:api`, to the race data; `pnpm test` fails while the file differs from what it makes. The example plugins in `examples/plugins/` are no part of a build: they are packages to zip and upload ([plugins.md](plugins.md#the-example-plugins)).

## The handbook

The handbook in `docs/user/` is built with mdBook 0.5.4 exactly, not just any 0.5. The reason is licensing: mdBook copies its theme, scripts, icons and fonts into the book, and the packages carry the licences of those files for this one version. They are checked in under `crates/slotpilot-server/third-party/mdbook/`, with the version in its `packages.json`. `packaging/check-mdbook.sh` compares `mdbook --version` with that entry and stops on a mismatch.

To raise mdBook, renew those licences together with the version in the workflows; the [README there](../../crates/slotpilot-server/third-party/mdbook/README.md) says how, and [Raising the pinned tools](releasing.md#raising-the-pinned-tools) lists every place that names the version. The about page's side of it is in [ui.md](ui.md#about-page).

### Screenshots

The pages mark the screenshots they want with an HTML comment, `<!-- screenshot: what it shows -->`. `ui/scripts/screenshots.ts` takes those it knows how to and writes them as PNG files to `docs/user/src/images/`, one per marker under a fixed name (such as `race-control/race-views-tv.png`), in a 1280×800 window (taller for a few long pages, 1440 wide or more for the **Race** page, so that it stands in two columns) with the English UI. It is run by hand, never in CI:

```sh
cd ui
pnpm screenshots            # every shot
pnpm screenshots results    # only shots whose file name contains "results"
```

It builds the UI and the service's debug binary (`cargo build -p slotpilot-server`), starts the service on a free port of `127.0.0.1` with a new data folder in the system's temporary folder, and fills it over the HTTP API (the race on the simulator, its drivers, cars and four-lane track are in `ui/scripts/race.ts`, which the update test and the soak run of [the check before a release](releasing.md#before-a-release-the-check) use too):

- the first administrator, a race control user, invented drivers, cars and a team, a four-lane track profile, and a practice and a race driven on the simulator in real time;
- a short practice and a five-lap race on a three-lane "Short track" for the winner screen with three drivers on the podium and a new track record, taken with reduced motion so it shows no confetti;
- the race on four lanes is named "Club race December" as it starts, so its result, printout, certificates and analysis show the name, and race control's setup shows it typed in;
- on the four lanes again: a race in which the cars burn fuel fast and one stops to refuel (the README's sports gauges), a race in heats with six drivers, the first duel of a tournament bracket (discarded), a race with tire wear in which race control calls rain, a short time race ending with the metre lap (race control's entry taken, then discarded), a race of three teams on the "Short track" with a driver change due (discarded, its two extra teams deleted), a practice with drivers waiting for a lane, a race evening of practice, qualifying and race, and a driver series of those races with two rounds still ahead, the first of which is driven at the very end for the race view of a finished race day;
- a track profile with an OSRP device on USB and an LED matrix as start light, never chosen, so nothing connects, and two posters it draws itself for the slide show.

Short notices that would float over a page are hidden in the pictures; those in race control's command bar stay, as they have a line of their own there.

A whole run takes about ten minutes. It then opens the pages and takes the pictures, stops the service and deletes the folder, so a real installation is never touched.

At the end it says how many shots it took and how many of them the pages already show (a picture `![…](…images/<file>)` counts as covered, also when its marker is gone), and lists the markers still open; the comment at the top of the script says why those are missing. A marker whose text changes no longer matches its shot, which the script warns about; keep the shot's text in the script in step with the page.

The same run takes the README's pictures, `readme-*.png` in `assets/screenshots/` (`pnpm screenshots readme` takes only those). They need no marker:

- the big picture at the top (`readme-hero.png`): pictures of one moment of a race on four lanes, the sports gauges in a light and a dark 1600×900 window shown as one screen split along a diagonal, with the phone view of two lanes in front at the lower right; the script lays them out on a small HTML page and takes a picture of it;
- the TV big screen mid-race in a dark 1600×900 window, a phone view of two lanes, the race page, the winner screen and the analysis of the race;
- two built-in themes in the dark colour scheme in a 1600×900 window, taken at the moment of the themes page's gallery: the TV big screen in Neon (`readme-theme-neon-tv.png`) and the sports gauges in Masters of the Circuit (`readme-theme-masters-of-the-circuit-sport.png`); `pnpm screenshots readme-theme` takes only these two.

The same pictures make GitHub's social preview, `social-preview.png` (1280×640, with the logo, the tagline and the systems): upload it under the repository's **Settings** → **General** → **Social preview**; the README does not show it. `pnpm screenshots readme` makes both again.

For the handbook it also takes pictures without a marker, shrunk with `optipng -o2 -strip all` before committing:

- a gallery of the race views: every design in the light and the dark colour scheme, taken at one moment of a race on four lanes (`race-control/design-<design>-light.png` and `-dark.png`, 1280×720; the phone view and the chaos button in a phone's window; the tournament bracket during the first duel of a bracket);
- the statistics' tab Activity (`race-control/statistics-activity.png`) with the invented year of a club (`ui/scripts/screenshotActivity.ts`) in place of the service's answer, as laps on the simulator do not count there;
- the lap log (`race-control/lap-log.png`) with invented laps in place of the service's answers, as the log keeps no laps of the simulator;
- the data import (`operations/data-import*.png`) with the files of a made-up club, which the example `fake_club` of `slotpilot-import` writes ([data-import.md](data-import.md#tests)); the import is undone afterwards;
- the TV big screen during the start countdown (`race-control/start-lights.png`);
- the club's example layout (`ui/scripts/screenshotLayouts.ts`, made over the API before the race and deleted after it) as a race view in both colour schemes (`race-control/own-layout-light.png` and `-dark.png`, 1280×720) for the page of own race views.

The themes page gets a gallery of the themes that come with SlotPilot: the TV big screen and the sports gauges in each of them, light and dark, opened by link (`theme=slotpilot-<theme>&mode=light` or `mode=dark`) and taken at the same moment as the designs (`operations/themes/<theme>-<design>-<mode>.png`, 1280×720; `pnpm screenshots themes/` takes only those).

For the **Themes** tab of the Extensions page (`operations/extensions.png`, opened at `/extensions/themes`, 1600 px wide and tall enough for the list of themes and the preview beside it, opened by a click on the row of the copy):

- the script copies the theme Neon as "Club colours" and chooses it for the display;
- it puts two folders into the data folder's `extensions` as if copied in by hand: one without a manifest and a theme with a colour that is not in hex;
- the theme editor (`operations/theme-editor.png`) then edits the copy with a logo of its own.

Afterwards the script deletes all three and chooses the standard look again, so the later pictures show it.

The pictures of certificates and printouts use a sample design of the club's own, "Club frame" (`sampleCertificateDesign`: a page across with a frame drawn in SVG as its background and a field of every kind, made over the API as the editor saves one), and a logo for printouts (`setPrintLogo`), each set only for these shots and deleted after:

- The certificates of the first race (`race-control/certificates.png`) show the design among the previews, and they, their cut for the introduction (`intro/records.png`) and the printed result (`race-control/results-print.png`) show the logo.
- On the **Certificates** tab (`operations/extensions-certificates.png`, 1600 px wide and tall enough for **Designs to copy**) the design is the one chosen, beside a design with a problem, put into the data folder by hand.
- The editor (`operations/certificate-editor.png`) edits it with the name field selected, and the certificates of the race are taken in it (`race-control/certificates-own.png`).

Afterwards the design chosen before is chosen again. The fields of the sample design keep clear of each other and of the frame's corners; when changing them, check the editor's picture.

The pictures of layouts (`layoutPages`; `pnpm screenshots layout` takes them and the race views of the example) use the layouts of `ui/scripts/screenshotLayouts.ts`, which a test (`src/lib/blockLayouts/screenshotLayouts.test.ts`) holds to the format's rules: the club's example "Club night" with its two images, and "Weather wall" with a block of a plugin that is not installed.

- The script makes both over the API as the editor saves them, a third on the starter layout switched off, and puts a layout without its `layout` into the data folder by hand.
- The **Layouts** tab (`operations/extensions-layouts.png`, 1600 px wide and tall enough for the preview) shows the list with the example's preview open.
- **New layout** opens the question which package it goes into, taken as the dialog alone (`operations/package-dialog.png`) and cancelled.
- The editor (`operations/layout-editor.png`, 1600×1250) edits the example with its text selected.

Afterwards the script deletes all four.

The pictures of plugins (`pnpm screenshots plugin` takes them and the introduction's card) use the example plugin `examples/plugins/board-view`:

- **During the race** the script copies the example into the data folder by hand, approves it with a club's name in its settings and makes a layout with its block (`pluginBlockLayout` in `ui/scripts/screenshotLayouts.ts`, whose test holds it to the format and to the example's block). At the moment of the designs' gallery it takes the plugin's view, dark (`operations/plugin-board-view.png`), the layout, light (`operations/plugin-news-block.png`), both 1280×720, and the card `intro/plugins.png`, and deletes both after the race.
- **For the extensions page** (`pluginPages`, 1600 px wide) it uploads a plugin with a mistake made in the script (`pit-timer`, whose view fails when shown), approves its package over the API and opens its view as the administrator, so that the error goes into its log; it copies in a plugin without a view or block (`lap-board`, listed with its problem).
- Then it uploads the example on the **Installed** tab, which asks to approve the package's plugins (`operations/plugin-switch-on.png`), and approves them. With a package made here of a theme and a layout added for this shot alone, it takes the tab with the example's details open below the list (`operations/extensions-installed.png`, 1600 px wide and tall enough for the details). It then saves the example's settings on the **Plugins** tab (`operations/plugins.png`, with the settings below the list) and opens the log of the plugin with the mistake (`operations/plugin-log.png`).

A package is uploaded as a ZIP file the service itself made: copied in by hand, exported and deleted. Afterwards the script deletes all three.

The pictures of a series at several tracks (`seriesPackage`; `pnpm screenshots series-package` takes only those) need two clubs, so after the tour the script starts a service with a fresh data folder for each, "Club track" and "Cellar Speedway", both with a logo:

1. The first makes the "Two Clubs Cup" with four race days and drives Day 1.
2. The second has a driver spelled in another way and two of one name when it imports the series package (`race-control/series-package-matching.png`). It then drives Day 2.
3. Both change the short name of one driver, and the first imports the package of the second (`race-control/series-package-preview.png`, with a conflict). The page of the series there (`race-control/series-package-export.png`) shows both days.

The feature cards of the introduction get pictures of their own, `intro/<card>.png` (`pnpm screenshots intro` takes only those): a cut of a page without the side menu, the part that tells what the card is about, so it can be read at the card's size.

Each is taken from the same moment as the page's own shot, which the script opens again with the same login, the menu closed, in a window of its own size and at twice the pixels (three times for the small certificate previews), and then scales to 960×600, the cards' shape of 16:10 (`docs/user/css/gallery.css`). `IntroCrop` in the script says which elements each one shows.

| Card | What it shows |
|---|---|
| `race-control` | the command bar and the standings of the first race |
| `fuel-rain` | the rain badge, race control's buttons with Dry, and the first two lanes with their penalties for slicks and their fuel and tire bars while it rains |
| `drivers` | the drivers and cars on the lanes in setup |
| `sign-up` | the two QR codes |
| `speech` | the tabs of the speech settings, the switch and the table of who speaks the announcements; only with a voice, as for the speech settings |
| `results` | the lap time chart of the analysis |
| `records` | two certificate previews |
| `evenings` | the overview table of a race evening |
| `layouts` | the preview of the layout editor with the example |
| `themes` | the logo and the first lane of the TV big screen in the theme Neon, dark, taken right after the themes' gallery |
| `plugins` | the example plugin's lap board whole, in a 1280×800 window, taken with the designs |

It needs a Chromium or Chrome and downloads none: it takes the program `SLOTPILOT_SCREENSHOT_BROWSER` names, else Playwright's own Chromium if it is installed, else `chromium`, `chromium-browser`, `google-chrome`, `google-chrome-stable` or `chrome` on the `PATH` (and Chrome's usual place on macOS and Windows). Without any, it stops and says so; `pnpm exec playwright install chromium` installs Playwright's own.

The **Browser settings** page (`operations/browser-settings.png`) shows two presets made for it, with the start page and one of them ticked; afterwards the setting is as before and the presets are gone.

The service page, its log, the automatic backups and a new API token show the data folder and the address. For these shots alone the script puts in the page what a system service on Linux in a club's network would show; only paths and addresses are changed, never numbers or features (`Camera.swaps`):

- `/var/lib/slotpilot` for its temporary data folder;
- `0.0.0.0:8080` for the address it listens on;
- `http://192.168.1.20:8080` (the address for displays it sets) for its own address in links;
- `192.168.1.20` for `127.0.0.1` in the log.

The speech settings are taken only with a Piper voice already on the computer: `SLOTPILOT_SCREENSHOT_VOICE` names its model (`<name>.onnx`, with `<name>.onnx.json` beside it), which the script uploads as the **Piper voices** tab does without internet, and Piper must be on the `PATH` or named by `SLOTPILOT_PIPER`; without a voice the pictures are skipped. It downloads no voice. For eSpeak NG to show as found, it must be on the `PATH` too, or named by `SLOTPILOT_ESPEAK`.

Nothing of the pictures is heard, so stand-ins do as well where Piper is not installed. Make them in a folder outside the repository, with the name of a real voice, as the page shows it:

```sh
cd <folder>
cat > speaker <<'END'
#!/bin/sh
# Writes two seconds of nothing in place of speech.
while [ $# -gt 1 ]; do
  [ "$1" = --output_file ] && head -c 88200 /dev/zero > "$2"
  shift
done
cat > /dev/null
END
chmod +x speaker
echo 'no model' > en_GB-alba-medium.onnx
echo '{"audio": {}, "language": {"family": "en"}}' > en_GB-alba-medium.onnx.json
```

Then, in `ui/`:

```sh
SLOTPILOT_PIPER=<folder>/speaker SLOTPILOT_ESPEAK=<folder>/speaker \
  SLOTPILOT_SCREENSHOT_VOICE=<folder>/en_GB-alba-medium.onnx pnpm screenshots speech
```

The OSRP shots, `operations/osrp-*.png` (`pnpm screenshots osrp` takes only those), need the OSC firmware's simulator `osc_sim`, built from the `host/` folder of [firmware-osc](https://github.com/element54/firmware-osc) (see [testing.md](testing.md#tests-that-only-run-by-hand)); `SLOTPILOT_SCREENSHOT_OSC_SIM` names the program, and without it they are skipped. The script starts it on port 7350 (another one if that is taken) and moves its pins itself:

1. the connector test of it as a new device (two pins made outputs, a few passes, an output switched);
2. a track profile "Club track with OSC" with it as the main device, chosen, for the test of the track profile (a car standing on lane 2's sensor);
3. the OSRP devices page and the device's **Settings** tab (a Wi-Fi network typed in, not saved) and **Firmware** tab (no update started);
4. at the end it chooses the club track again and stops the simulator.

The pictures show the device at `192.168.1.50:7350` in place of `127.0.0.1`, and the serial number of any USB port of the computer as an invented one.

These pages look for OSRP devices by mDNS, which asks the whole network, so the script takes the OSRP shots only on a computer with no network interface but loopback (and, on Linux, dummy interfaces), and skips them elsewhere. On Linux, run it in a network namespace of its own, which needs no root; nothing in the run needs the network once the dependencies are installed:

```sh
cd ui
unshare --user --map-root-user --net sh -c 'ip link set lo up &&
  SLOTPILOT_SCREENSHOT_OSC_SIM=<firmware-osc>/build/osc-host/osc_sim pnpm screenshots osrp'
```

No page of these starts a search over Bluetooth LE by itself, and the script never clicks **Bluetooth search**.

The network settings with an address worked out, `operations/network-settings.png` (`pnpm screenshots network` takes only that one), need a network that the service can work its address out from, which must show nothing of the computer:

- The tour's service listens on `127.0.0.1` only and has a fixed address for displays, so for this shot the script starts a second service with a fresh data folder on `0.0.0.0:8080` (another port if that is taken, shown as 8080), creates its administrator and takes the page with **Automatic** chosen.
- It does so only where nothing can leave the computer and its one network is a dummy interface at `192.168.1.20`, the invented address the other pictures show; a dummy interface sends nothing anywhere.

On Linux, give the namespace such an interface (it needs no root either; the OSRP shots work in it too, so one run can take both):

```sh
cd ui
unshare --user --map-root-user --net sh -c 'ip link set lo up &&
  ip link add eth0 type dummy && ip addr add 192.168.1.20/24 dev eth0 && ip link set eth0 up &&
  pnpm screenshots network'
```

Look at every new picture before using it:

- Leave out one that shows anything of the computer it was taken on (a path, a host name, an address of its network) or anything else broken or misleading.
- A picture the handbook uses takes its marker's place as a Markdown image with a path relative to the page, such as `![The TV big screen during a race …](../images/race-control/race-views-tv.png)`, so it works in mdBook, on GitHub and under `/docs`; the alt text says in one sentence what the picture shows.
- Markers without a picture stay as the list of what is still missing.
- Commit only the pictures used, shrunk losslessly first with `optipng -o2 -strip all <files>`.

## Comparing the race views

`pnpm viewshots` (`ui/scripts/viewshots.ts`) takes pictures of every race view and of every certificate design the same way each time, and compares two runs pixel by pixel: to show that a change of the code behind the race views or the certificates left them as they were. Unlike `pnpm screenshots` it drives no race, so a run takes the same pictures every time, and it writes nothing into the repository. It is run by hand, never in CI:

```sh
cd ui
pnpm viewshots <folder>                        # a run into a new or empty folder outside the repository
pnpm viewshots <folder> tv-                    # only the pictures whose file name contains "tv-"
pnpm viewshots <folder> certificate-           # only the certificates
pnpm viewshots compare <a> <b> <diff>          # run <b> against run <a>
pnpm viewshots compare <a> <a2> <b> <diff>     # run <b> against two runs of the reference
```

The folder can also come from `SLOTPILOT_VIEWSHOTS_DIR`; `SLOTPILOT_VIEWSHOTS_JOBS` says how many pages are taken at the same time (4). A run:

1. builds the UI and the service's debug binary and starts the service with a fresh data folder as `pnpm screenshots` does (the helpers both share are in `ui/scripts/service.ts`; `SLOTPILOT_SERVER_BINARY` names a service built already, which is then taken instead);
2. creates the first administrator and a race control user, puts four drivers on a four-lane track with a logo and the lanes' lengths, in setup;
3. makes the starter layout a package named "Club layout" (`POST /api/layouts`, id `club-layout/club-layout`): a race view of one's own, before the first set takes it.

Then it takes, in the browser `pnpm screenshots` uses, 323 pictures in four sets (`ui/scripts/viewshots-lib.ts` lists them):

- **Previews** of the sample race, opened as a preview frame opens them (`preview=1`, paused at a scene):
  - each view at each of the four scenes, light and dark, at the size it is made for and at 1280×720 (`tv-racing-dark-1920x1080.png`), and at each scene in the theme Neon, dark (`tv-racing-neon-dark-…`);
  - the finish without the winner screen (`winner=off`) on the nine views with lanes (`-finished-nowinner-`); the TV big screen with lanes 1 and 3 and in German, the phone view with lane 2;
  - last the seeded layout, opened by its id and named `layout-…` (`layoutShots`): at each scene light and dark at 1920×1080 and 1280×720 (its wide variant), dark at 1080×1920 and 390×844 (its tall and phone variants), in the theme Neon, and the finish without the winner screen.
- **Replays**: the sample race replayed by each view on its own, not as a preview, paused while racing (`replay-tv-dark.png`): with the replay's notice and bar.
- **Live** on the seeded track, no run under way (`live-tv-dark.png`):
  - each view logged out, with the track's logo in the header;
  - the TV big screen without the logo (`track_logo=off`) and asking about its sound (`sound=on`); the phone view asking for its lanes and with none of the track's lanes (`lanes=9`); the chaos button on its arm screen and armed;
  - logged in as race control the TV big screen, the phone view, the chaos button and the bracket with race control's buttons;
  - last the armed chaos button warning of a lost connection, taken after the service stopped.
- **Certificates**, after the live set and before the lost connection, as what they show is seeded only then and so changes none of the views (`certificateShots`): each of the five designs built in and the starter design of one's own (`POST /api/certificate-designs`, named `own`) in the real print view, logged out, so choosing a design keeps nothing.
  - What they show: four drivers of their own with photos and four cars with images (plain SVG shapes), two saved teams of them, a driver series with a race of ten laps on the seeded track and the same race on a track profile that is gone, and a team series with a race of the two teams, all imported as result files (`certificateResult`, `POST /api/series/{id}/import`) with fixed times; the races' certificate texts are kept (`PUT /api/results/{id}/certificate`).
  - Each design in five variants, `certificate-<design>-<variant>.png`: `race-1` (the winner with photo, car image, values of a race, the texts and the track's logo), `race-3` (third place, a long name to fit), `team-1` (the winning team with its drivers), `series-1` (the series' leader with points, wins and rounds, opened at `/series/<id>/certificates`) and `race-1-no-track-logo` (the track's logo does not load, so the chain ends at the theme's or SlotPilot's).
  - Each is taken as printed (`emulateMedia` print, light) in a window of A4 upright at 96 pixels an inch (794×1123, `a4Size`), one printed page alone (an element picture of `.sheet`). The design is chosen by a click event on its radio button, and the page is taken once its pictures (the logo, which every design shows, and the photos) have loaded and their number stays the same for half a second. The designs built in are only upright, so no page on its side is taken.

How the pictures are kept comparable:

- **Names:** the pictures of the race views are named after the views' short names, so runs compare across a change of the views' addresses; the views are opened by their ids. Both scripts take the views' names from the app's own list, `ui/src/lib/views/viewIds.ts` (a module without imports that plain Node loads), and build every view's address from its id (`viewPath`); a test in `viewshots-lib.test.ts` holds them to it.
- **Steadiness:** each page runs on a stopped clock at a fixed time (Playwright's `page.clock`; the warning of the lost connection lets it run on by 3 s), with reduced motion (no confetti), without animations and a text cursor, and without a mouse move (no menu button); the chaos button is armed by a click event alone.
- **Masks:** each page is taken once its fonts and pictures are loaded and the race is in, and taken twice: the pixels that differ between the two takes are the picture's mask, `<name>.mask.png` beside it (white where they differed).
- **Index:** `viewshots.json` in the folder lists the id of the seeded layout, the ids of what the certificates show (`certificates`) and the pictures with their addresses, their unsteady pixels and, for the TV big screen and the timing tower, how many entries of the race's log they show; the run ends with these counts.

A run takes two to three minutes.

The comparison decodes the PNG files in the browser, so it needs no package of its own:

- A pixel counts as differing when one of its channels differs by more than 2 of 255 (`TOLERANCE`): from one run to the next the browser draws text and the edges of round shapes a level or two apart. `--tolerance 0` right after `compare` counts every change.
- It reports each picture: `same`, `same` with pixels that differ only inside a mask, `DIFFERS` with the number of pixels, `SIZE`, `MISSING` (not in the new run) or `NEW` (not in every reference: a picture added to the list shows as `NEW`, and so fails the comparison, until the references are taken again with it).
- The masks of every run given count, and with two or more reference runs the pixels in which they differ from each other count as masked too: take the reference twice.
- For each picture that differs, `<diff>` gets a picture of it, faded, with the differing pixels red and the masked ones blue. The command ends with code 1 if any picture is not the same.

What it does not show, as it needs a race running and so is never the same twice:

- speeds during a run, rain, the ghost, sound and announcements;
- the heat and race evening screens and a bracket's result over another view, also in the Vintage look;
- the slide show and the phone's warning while a run is under way;
- the log of the TV big screen and the timing tower (empty in every picture: a replay opened paused has no events before it).

For these, compare two runs of `pnpm screenshots` and check them by hand on the service with the simulator.

## Checking the screen sizes

`pnpm sizecheck` (`ui/scripts/sizecheck.ts`) opens the pages of the UI at common screen sizes, takes a picture of each and checks its layout. It is run by hand, never in CI:

```sh
cd ui
pnpm sizecheck <folder>        # every page, into a new or empty folder outside the repository
pnpm sizecheck <folder> B,A    # only the pages of these tiers, in this order
```

**Sizes and tiers** are in `ui/scripts/sizecheck-lib.ts`. Three sizes are smartphones (360×800, 390×844 and 844×390, with touch), six are large screens (800×1280 with touch, 1280×600, 1280×720, 1920×1080, 2560×1440, 3840×2160), and the timing tower is also taken at 1080×1920. Every page has a tier, which says what it has to do where:

| Tier | Smartphone | Large | Pages |
| --- | --- | --- | --- |
| A | full | full | what everyone and race control use anywhere: race, results, drivers, sign-ups, the login and the first administrator … |
| B | full | usable | the phone view and the chaos button |
| C | usable | full | analysis, editing series, race days and plans, race profiles, logs, the admin pages |
| D | not looked at | full | the other race views, the layout editor |

A new page of the menu needs an entry in `pageSpecs`, with its states (a form, a tab, a moment of a race); a test fails until it has one. A new built-in race view is in tier D by itself. Views and layouts out of extension packages are left out.

**A run** builds the UI and the service's debug binary (or takes `SLOTPILOT_SERVER_BINARY`) and starts the service as `pnpm viewshots` does, with a fresh data folder. Before it creates an administrator it takes the page of a new installation. It seeds a club with long names, races on six lanes, a race in heats, an evening and a series with race days ahead, then goes through the phases of a race, from setup over the start lights to the finish, and takes the pages that belong to each. The race views are also taken in a replay of their own, while racing and at its end. The pages are in German, whose texts are longer, and in the light colour scheme. `SLOTPILOT_SIZECHECK_JOBS` says how many pages are open at the same time (4); tiers B and A take about ten minutes.

**The folder** gets, for each page, state and size, the window as a picture (`<tier>_<page>_<number>-<state>_<size>.png`) and, if the page scrolls, the whole page (`…_full.png`), and the findings as `report.md` to read and `report.json`. The same finding at several states and sizes is one line. The same finding in other severities is a line of its own. Findings do not make the command fail: they are for a person to judge, with the picture. A page that could not be taken does, once the others are done; the report lists it.

**The checks** (`ui/scripts/sizecheck-page.js`, which runs in the page):

- The page scrolls sideways, with the elements that stick out. A table that scrolls in its own container is fine.
- On a large screen, a button or field lies out of sight in such a container, as the buttons at the end of a table's rows.
- Text, controls or pictures lie outside the window where nothing scrolls to them, or are cut off without an ellipsis.
- Something is wider than the panel, field or card it is in; in a race view also text that sticks out of its panel, row or card at any side.
- A control is covered by something else wherever it is scrolled to, looked up at nine points; in a race view also text under something that stays in place, such as lamps or a button. An empty area there may be covered, and so may a dash or a sign where there is no value (`tells`).
- A bar that stays in place while the page scrolls takes more than 35 % of the window's height (`crowds`; on a page that does not scroll it is in nobody's way).
- A touch target is smaller than 24×24 pixels (an error) or 44×44 (a hint), at the sizes with touch. A field counts with its label, a link in a table with its row if that opens too; links within a text are left out, and a larger area around a button counts.
- A race view scrolls.

Where a page only has to be usable, a finding counts a step less.

## Third-party licences

The build script also lists every crate the service and the tray are linked with, together with its licence texts, for the about page. It reads them with `cargo metadata --offline`, which needs every crate of the workspace downloaded, not only those just built. Run `cargo fetch --locked` first.

If the list cannot be made, a normal build only warns ("no third-party licences for the about page"). With `SLOTPILOT_REQUIRE_LICENSES=1` the build fails instead. `packaging/build.sh` sets it, so no package goes out without the licences.

Some crates are published without the text of their licence. Those texts are checked in under `crates/slotpilot-server/third-party/crates/`, each for one version of the crate; after an update of such a crate, a test fails until they are checked again, as the [README there](../../crates/slotpilot-server/third-party/crates/README.md) says.

Licences of what the service carries without a crate of its own are checked in under `crates/slotpilot-server/third-party/`: Swagger UI's bundled libraries (`swagger-ui/`) and mdBook's files (`mdbook/`). The build script copies them into its output folder, from where `packaging/build.sh` takes them into each package.

The UI's packages come in its own list (`ui/dist/licenses.json`, [ui.md](ui.md#ui-licences)). Besides, `packaging/build.sh` copies two of their notices into each package's `third-party/` folder: Lucide's, and those of the HEIC decoder, the one package under LGPL-3.0 (`libheif-js-LICENSE.txt`, the LGPL, and `libheif-LICENSE.txt`, libheif's own file with the GNU GPL the LGPL builds on).

## Packages

The scripts in `packaging/` build the archives, packages and installers. They are bash scripts that run the same on your machine as in CI (`.github/workflows/packages.yml`); on Windows they run in Git Bash. Results go to `dist/packages/`, which git ignores. [Packages in operations.md](operations.md#packages) describes the scripts, the rules every package follows and the package tests; this section only shows how to run them.

### Step 1: build and stage

After the UI and the handbook are built, `packaging/build.sh` builds the service and the tray for one target and collects what every package carries in `dist/stage/<target>/`: both programs, `LICENSE`, `README.md` and a `third-party/` folder with the notices.

```sh
pnpm --dir ui install --frozen-lockfile && pnpm --dir ui build
packaging/check-mdbook.sh && mdbook build docs/user
packaging/build.sh x86_64-unknown-linux-gnu
```

It takes a Rust target triple. For your own machine, `rustc -vV` prints it as `host:`. It needs `jq`. It refuses to run when `ui/dist/index.html` or `docs/user/book/index.html` is missing, where a plain release build would only warn, and it runs `packaging/check-mdbook.sh` whenever an `mdbook` is on the path.

Releases are built with Rust 1.101.0 (`RUST_VERSION` in `packages.yml`), not the latest stable. To build exactly like CI, use that toolchain:

```sh
rustup toolchain install 1.101.0
RUSTUP_TOOLCHAIN=1.101.0 packaging/build.sh x86_64-unknown-linux-gnu
```

### Step 2: the packages

Each of these scripts makes its packages from `dist/stage/<target>/`:

| Script | Runs on | Makes in `dist/packages/` | Needs |
|---|---|---|---|
| `packaging/archive.sh <target>` | any | `slotpilot-v<version>-<target>.tar.gz`, `.zip` for Windows | `tar`; `7z` for Windows |
| `packaging/debian/build.sh <target>` | Linux | `slotpilot_<version>_<arch>.deb` (the service) and `slotpilot-desktop_<version>_<arch>.deb` (the tray) | `dpkg-dev`, `rsvg-convert` |
| `packaging/appimage/build.sh <target>` | Linux | `SlotPilot-<version>-<arch>.AppImage` | `mksquashfs`, `rsvg-convert` |
| `packaging/windows/build.sh` | Windows (Git Bash) | `SlotPilot-<version>-windows-x86_64-setup.exe` | Inno Setup, downloaded into `dist/tools/` |

On Debian and Ubuntu, the Linux tools come from the packages `dpkg-dev`, `librsvg2-bin` and `squashfs-tools`. The AppImage runtime and Inno Setup are downloaded by `packaging/fetch.sh` in a fixed version and checked against a SHA-256 checksum. The Windows script also runs elsewhere with Wine, which is good enough to try the script; read the head of the script first.

`packaging/version.sh` words the version for each package. A checkout of the release tag gives the plain version; any other commit gives a development version such as `0.1.1-dev.<time>.<commit>` after 0.1.0, which sorts between the release before it and the one it leads to (see [releasing.md](releasing.md#pre-releases-and-development-versions)). It needs the tags: in a shallow clone, every build is worded as before the release.

macOS has no package in the releases, and CI builds none: GitHub often cancels macOS jobs for want of a runner. People build the app themselves on a Mac, as the handbook's [macOS page](../user/src/operations/installation/macos.md) shows: `packaging/build.sh` for the Mac's own target (`aarch64-apple-darwin` or `x86_64-apple-darwin`), then `packaging/macos/build.sh <target>`, which makes `SlotPilot.app` in `dist/macos-apple-silicon/` or `dist/macos-intel/` and the disk image `SlotPilot-<version>-macos-apple-silicon.dmg` or `-macos-intel.dmg`, signed ad hoc. It needs the system's `plutil`, `sips`, `iconutil`, `codesign` and `hdiutil`; `packaging/test/macos.sh` tries the disk image.

The Arch Linux packages are built differently, with `makepkg` from the PKGBUILD in `packaging/arch/`, which runs all the steps above itself:

```sh
cd packaging/arch && makepkg -si
```

### Building for other systems

Each package is built on the system it is for; the repository has no cross-compiling setup. Linux programs are built on Ubuntu 22.04, so they link against its older glibc and also run on Debian 12 and Raspberry Pi OS (bookworm). A program built on a newer distribution may not start there.

On an Apple silicon Mac, the Intel build (`x86_64-apple-darwin`) can be cross-compiled too, after `rustup target add x86_64-apple-darwin`.

## The tray

The tray (`slotpilot-tray`) is a separate program that starts the service as its child. `packaging/build.sh` builds it together with the service.

- The archives, the AppImage, the Windows installer and the macOS app built by hand carry it; on Debian and Arch Linux it is the package `slotpilot-desktop`.
- Built by hand, it is `cargo build --release -p slotpilot-tray`; it looks for `slotpilot-server` in its own folder first, else on the `PATH`.
- Its build script turns `ui/public/icon.png` into the tray's icons and, on Windows, puts the icon and the version into the executable.

How it works is in [Desktop tray](operations.md#desktop-tray).

## The online docs

The handbook and the API reference (Swagger UI) are also published on GitHub Pages. `packaging/pages.sh` builds them the same way the pages workflow does. To build the `dev/` folder, as `main` gets it:

```sh
packaging/pages.sh build dev /tmp/pages/out
```

This builds the handbook with the online site URL and the files only the online docs get (from `docs/user/online/`), and adds `api/` with Swagger UI and this commit's `schemas/openapi.json`. It needs mdBook 0.5.4 and `unzip`, and no network access: Swagger UI's files come from the archive in `crates/slotpilot-server/third-party/swagger-ui/`. Releases use `build vX.Y.Z` instead of `build dev`.

How to look at the result locally, what each folder holds and how publishing works is in [Online docs in operations.md](operations.md#online-docs).

## Next

- [testing.md](testing.md): the checks to run before a pull request, including the link check of the docs.
- [releasing.md](releasing.md): versions, the changelog and publishing a release.
