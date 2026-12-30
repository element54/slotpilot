<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo-light.png" alt="SlotPilot – Race Control" width="560">
  </picture>
</p>

<p align="center">
  <strong>Open-source race management for slot-car tracks.</strong><br>
  Lap counting, race control and live race views in the browser.
</p>

<p align="center">
  <a href="https://github.com/element54/slotpilot/actions/workflows/ci.yml?query=branch%3Amain"><img src="https://img.shields.io/github/actions/workflow/status/element54/slotpilot/ci.yml?branch=main&label=CI" alt="CI status of main"></a>
  <a href="https://github.com/element54/slotpilot/releases"><img src="https://img.shields.io/github/v/release/element54/slotpilot?sort=semver&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License: MIT"></a>
  <a href="https://element54.github.io/slotpilot/"><img src="https://img.shields.io/badge/docs-handbook-blue" alt="Handbook online"></a>
  <a href="#get-it"><img src="https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux%20%7C%20Raspberry%20Pi-blue" alt="Platforms: Windows, macOS, Linux, Raspberry Pi"></a>
</p>

<p align="center">
  <img src="assets/screenshots/readme-hero.png" alt="The sports gauges of four lanes during a race, half in the light and half in the dark colour scheme, with the phone view of two lanes in front" width="100%">
</p>

SlotPilot runs the races on your track, whether it is a home layout, a club track or an evening of racing with friends. One service on the computer wired to the track counts the laps; race control, a TV for the audience and the drivers' phones open it in any browser on the network. Everything stays local: no cloud, and its pages load nothing from the internet. It runs on Windows, macOS, Linux and the Raspberry Pi.

## Highlights

<img src="assets/screenshots/readme-phone.png" alt="The phone view of two lanes with the Chaos button" width="230" align="right">

- **A race view for every screen.** A TV big screen, a timing tower, driver cockpits, three analog designs (sports gauges, chronograph, vintage board), lane boards with every value and a phone view, each opened by link or QR code without a login; a winner screen with a podium when the race is over. Logged in as race control, you can run a whole race day from one of them.
- **Race views of your own.** Put the race clock, the standings, the lane cards, the club's logo and a sponsor where you want them, in an editor with the real race view as its preview; or copy the TV big screen and change it. Variants for screens across, upright and phones. Plugins add race views and blocks of their own, written in JavaScript.
- **Your club's look.** Three themes come with it (Neon, Scanner, Masters of the Circuit), or make your own with the club's colours, fonts, logo and a background image behind the race views. The race views and the other pages each have a theme of their own, in a light and a dark colour scheme. Printouts and certificates carry the club's logo.
- **Guests sign themselves up.** They scan a QR code and enter their name, a photo and their car on their own phone; race control accepts each one, car included.
- **More than counting laps.** Fuel and pit stops, tire wear and rain, five-light start lights, a traffic light or a drag tree on screen and on lamps at the track, false starts and reaction times, ready buttons at the track, a Le Mans start, chaos from any phone, and teams handing their car over.
- **From one race to a whole season.** Practice and qualifying, in turns and in groups if there are more drivers than lanes, lap and time races, heats with lane rotation, knock-out and consistency races, pursuit and handicap starts from the qualifying, tournament brackets, race series with points, which can go from club to club in one file, and race days, planned ahead for a whole season, that run section after section.
- **Fair results.** Lap times come from the controller's hardware timestamps; race control gives penalties and corrects laps a sensor missed, during the run or afterwards.
- **Nothing gets lost.** Results with every lap time, a log of every lap driven on the track, a lap time analysis, records, statistics, certificates in five designs or a design of the club's own, and replays on the displays; a run survives a crash of the service, and backups run on their own and before every update. Results and laps of an earlier race program can be imported.
- **It speaks.** Fastest laps, lead changes, the final lap and low fuel are announced on each display, with voices made offline by Piper or eSpeak NG. If one of them cannot speak, the next one does.
- **Your hardware, or none.** The Cockpit-XP USB-Box and Cockpit-XP Arduino Due, open hardware over [OSRP](https://github.com/element54/osrp) such as the [OSC firmware](https://github.com/element54/firmware-osc) on an ESP32 or Raspberry Pi Pico 2, a Raspberry Pi's own pins, LED start lights, the Carrera Digital Control Unit (not yet tried on a real one) and the Bepfe-Impulselektronik (not yet tried on a real box); the built-in simulator lets you try it all from the keyboard.
- **In English and German**, the browser UI and the race views, with the handbook built in.
- **Open to other programs.** An HTTP and WebSocket API described in OpenAPI, with Swagger UI and API tokens, for overlays and tools of your own.

<br clear="right">

<table>
  <tr>
    <td width="50%"><img src="assets/screenshots/readme-race-control.png" alt="The race page during a race"><br><em>Race control in the browser</em></td>
    <td width="50%"><img src="assets/screenshots/readme-winner.png" alt="The winner screen with the final standings"><br><em>The winner screen</em></td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/screenshots/readme-tv.png" alt="The TV big screen during a four-lane race"><br><em>The TV big screen for the audience</em></td>
    <td width="50%"><img src="assets/screenshots/readme-analysis.png" alt="The lap time chart of a saved race"><br><em>Lap time analysis of a saved race</em></td>
  </tr>
  <tr>
    <td width="50%"><img src="assets/screenshots/readme-theme-neon-tv.png" alt="The TV big screen during a race in the theme Neon, dark"><br><em>Theme Neon on the TV big screen</em></td>
    <td width="50%"><img src="assets/screenshots/readme-theme-masters-of-the-circuit-sport.png" alt="The sports gauges during a race in the theme Masters of the Circuit, dark"><br><em>Theme Masters of the Circuit on the sports gauges</em></td>
  </tr>
</table>

## Get it

Download SlotPilot from the [releases](https://github.com/element54/slotpilot/releases) and follow the guide for your system. On macOS you build it yourself; the guide shows how.

| System | Guide |
|---|---|
| Windows 10 and 11 | [Windows](https://element54.github.io/slotpilot/latest/operations/installation/windows.html) |
| macOS 11 and later | [macOS](https://element54.github.io/slotpilot/latest/operations/installation/macos.html): build it yourself |
| Debian, Ubuntu, other Linux desktops, Arch Linux | [Linux](https://element54.github.io/slotpilot/latest/operations/installation/linux.html) |
| Raspberry Pi OS (64-bit) | [Raspberry Pi](https://element54.github.io/slotpilot/latest/operations/installation/raspberry-pi.html) |
| Windows and Linux, without installing | [Archives](https://element54.github.io/slotpilot/latest/operations/installation.html#archives) |

No track at hand? The built-in simulator stands in for it: [your first race with the simulator](https://element54.github.io/slotpilot/latest/getting-started/first-race.html).

## Documentation

- **Handbook**: online at https://element54.github.io/slotpilot/, at `/docs` in every running service, and as source in [`docs/user/`](https://github.com/element54/slotpilot/tree/main/docs/user).
- **API for other programs**: [the handbook's API page](https://element54.github.io/slotpilot/latest/reference/api.html) (source `docs/API.md`); every running service serves its OpenAPI description at `/api/openapi.json` and Swagger UI at `/api/docs`.
- **Theme, layout and plugin authors**: the handbook's pages [Theme format](https://element54.github.io/slotpilot/latest/reference/theme-format.html), [Layout format](https://element54.github.io/slotpilot/latest/reference/layout-format.html), [Plugin format](https://element54.github.io/slotpilot/latest/reference/plugin-format.html) and [Writing plugins](https://element54.github.io/slotpilot/latest/reference/writing-plugins.html), the example plugin [`examples/plugins/board-view`](https://github.com/element54/slotpilot/tree/main/examples/plugins/board-view) and the JSON schema [`schemas/slotpilot.extension.v1.schema.json`](https://github.com/element54/slotpilot/blob/main/schemas/slotpilot.extension.v1.schema.json).
- **Developers**: [developer documentation](https://github.com/element54/slotpilot/blob/main/docs/development/README.md), [getting started](https://github.com/element54/slotpilot/blob/main/docs/development/getting-started.md), [building](https://github.com/element54/slotpilot/blob/main/docs/development/building.md) and [contributing](https://github.com/element54/slotpilot/blob/main/CONTRIBUTING.md).
- **OSRP**, the Open Slot Racing Protocol: the submodule [`osrp/`](osrp), from [element54/osrp](https://github.com/element54/osrp).
- **Firmware** for OSRP devices, OSC (Open Slot Central): [element54/firmware-osc](https://github.com/element54/firmware-osc).

## Building it yourself

SlotPilot is written in Rust with a Svelte + TypeScript UI: [getting started](https://github.com/element54/slotpilot/blob/main/docs/development/getting-started.md) goes from the clone to a running service, [building](https://github.com/element54/slotpilot/blob/main/docs/development/building.md) to release builds and packages.

## License

SlotPilot is licensed under the MIT License, see [`LICENSE`](LICENSE); versions before 16 December 2026 were licensed under GPL-3.0-or-later. Third-party parts keep their own licences: the UI's fonts (SIL Open Font License), its HEIC decoder [libheif](https://github.com/strukturag/libheif) with libde265 via [libheif-js](https://github.com/catdad-experiments/libheif-js) (LGPL-3.0), the [Lucide](https://lucide.dev) icons (ISC, those from Feather MIT), and the theme, scripts, icons and fonts that [mdBook](https://github.com/rust-lang/mdBook) (MPL-2.0) puts into the handbook. The about page (`/about`) lists every third-party component with its licence text.
