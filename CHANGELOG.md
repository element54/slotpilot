# Changelog

All notable changes to SlotPilot are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
It is generated from the commit messages with [git-cliff](https://git-cliff.org) (`git-cliff -o CHANGELOG.md`).

## [0.1.0] - 2026-12-17

First release. SlotPilot is an open-source race management system for slot-car tracks: one local service counts the laps, and race control, the displays and the drivers' phones open it in a browser on the same network, with no cloud.

### Racing

- Practice, qualifying, lap and time races, mini, knock-out and consistency races, races in heats with lane rotation, and tournament brackets.
- Race control in the browser: start lights as in Formula 1 with false starts, pauses, chaos, track power, penalties and lap corrections.
- Fuel and pit stops, tire wear and rain; drivers, cars and teams that hand their car over.

### Race views

- A TV big screen, a timing tower, driver cockpits, three analog designs (sports gauges, chronograph, vintage board), a phone view and a chaos button, light or dark, opened by link or QR code without a login.
- A winner screen, presets for each display, and spoken announcements and tones with voices made offline.

### Results and statistics

- Every run is saved with all its lap times, to print, export as JSON or CSV, analyse and replay; a run survives a crash of the service.
- Track records, statistics per driver, certificates in five designs, race series with points and race evenings from a template.

### Guests and users

- Guests sign themselves up by QR code on their own phone; race control accepts them.
- Spectators and drivers need no account; users log in as race control or administrator. API tokens give other programs the HTTP and WebSocket API.

### Hardware

- 1 to 16 lanes on the Legacy USB-Box, the Legacy Arduino Due, OSRP devices over USB, the network or Bluetooth LE, or a Raspberry Pi's own pins; LED start lights over Adalight; a simulator for trying it all without a track.

### Operations and platforms

- Installers and packages for Windows, macOS, Debian, Ubuntu, Raspberry Pi OS, AppImage and Arch Linux, and archives; a tray on the desktop or a system service without one.
- Backup and restore, also automatic; the browser UI in English and German, with the handbook built in.

The [handbook](https://element54.github.io/slotpilot/) describes it all.

[0.1.0]: https://github.com/element54/slotpilot/releases/tag/v0.1.0

