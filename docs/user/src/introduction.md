# Introduction

SlotPilot runs the races on your slot-car track, from a quick heat with friends to a club's whole season. It is one service on the computer wired to the track: race control, a TV for the audience and the drivers' phones open it in any browser on the same network. There is no cloud, and nothing is loaded from the internet.

## What it does

<div class="features">
<div class="feature"><a href="race-control/practice-qualifying-race.md"><img src="images/getting-started/first-race-running.png" alt="The Race page during a race, with the buttons Pause, End with result, Restart and Discard, the standings of two lanes and the penalty and lap correction fields below." width="320"></a><p><strong>Race control in the browser</strong>Start, pause, restart or end a run, give penalties and correct laps a sensor missed. Lap times are stamped by the track's hardware, to the millisecond. <a href="race-control/practice-qualifying-race.md">Practice, qualifying and race</a>, <a href="race-control/penalties-and-corrections.md">penalties and corrections</a>.</p></div>
<div class="feature"><a href="race-control/practice-qualifying-race.md#start-lights-and-false-starts"><img src="images/race-control/start-lights.png" alt="The start lights over a race view: five columns of red lights, three of them lit." width="320"></a><p><strong>Start lights as in Formula 1</strong>Five red lights with tones on every display, lamps or an LED strip at the track if you like, and false starts caught. <a href="race-control/practice-qualifying-race.md#start-lights-and-false-starts">Start lights and false starts</a>.</p></div>
<div class="feature"><a href="race-control/fuel-and-pit-stops.md"><img src="images/race-control/fuel-rain.png" alt="The Race page while it rains, with a fuel and a tire bar per lane and time penalties for laps on slicks." width="320"></a><p><strong>Fuel, tires and rain</strong>Cars use fuel and wear their tires lap by lap, refuel at the pits and meet rain at random or when race control calls it. <a href="race-control/fuel-and-pit-stops.md">Fuel and pit stops</a>.</p></div>
<div class="feature"><a href="race-control/drivers-cars-teams.md"><img src="images/race-control/drivers-cars-teams-lanes.png" alt="The Race page in setup with a driver and a car on each lane, and a team of two drivers sharing lane 2." width="320"></a><p><strong>Drivers, cars and teams</strong>Photos straight from the phone, car images, a winner melody of their own, and teams that hand their car over during the race. <a href="race-control/drivers-cars-teams.md">Drivers, cars and teams</a>.</p></div>
<div class="feature"><a href="race-control/guest-sign-up.md"><img src="images/race-control/guest-sign-up.png" alt="The Sign-up page with the QR codes for the Wi-Fi and the sign-up, and a guest's sign-up waiting to be accepted." width="320"></a><p><strong>Guests sign themselves up</strong>They scan a QR code and enter their name, photo and car on their own phone; race control accepts them. <a href="race-control/guest-sign-up.md">Guest sign-up by QR code</a>.</p></div>
<div class="feature"><a href="race-control/race-views.md#announcements-and-tones"><img src="images/race-control/speech-settings.png" alt="The speech output settings: who speaks the announcements, the cache, and Piper and eSpeak NG found by the service." width="320"></a><p><strong>It speaks</strong>Fastest laps, lead changes, the final lap and low fuel are announced on each display, with voices made offline. <a href="race-control/race-views.md#announcements-and-tones">Announcements and tones</a>.</p></div>
<div class="feature"><a href="race-control/results-and-analysis.md"><img src="images/race-control/results-analysis.png" alt="The lap time analysis of a race on four lanes, with a line per lane and the most consistent driver below." width="320"></a><p><strong>Results and analysis</strong>Every run is saved with all its lap times, to print, export, analyse and replay on the displays. <a href="race-control/results-and-analysis.md">Results and analysis</a>.</p></div>
<div class="feature"><a href="race-control/records-statistics-certificates.md"><img src="images/race-control/certificates.png" alt="The certificates of a race, with previews of the five designs and the drivers to print them for." width="320"></a><p><strong>Records, statistics, certificates</strong>Track records, each driver's figures over time, and certificates in five designs. <a href="race-control/records-statistics-certificates.md">Records, statistics and certificates</a>.</p></div>
<div class="feature"><a href="race-control/race-evenings.md"><img src="images/race-control/race-evenings-overview.png" alt="The overview of a finished race evening: a row per driver with the place, the best lap and a column per section." width="320"></a><p><strong>Race evenings and series</strong>Run an evening section by section from a template, and count races into a series with points. <a href="race-control/race-evenings.md">Race evenings</a>, <a href="race-control/heats-and-series.md#race-series">race series</a>.</p></div>
</div>

**Race formats**: [practice and qualifying](race-control/practice-qualifying-race.md#practice), [lap and time races](race-control/practice-qualifying-race.md#races), [mini races](race-control/practice-qualifying-race.md#mini-races), [knock-out races](race-control/practice-qualifying-race.md#knock-out-races), [consistency races](race-control/practice-qualifying-race.md#consistency-races), and for more drivers than lanes [races in heats](race-control/heats-and-series.md#races-in-heats) and [tournament brackets](race-control/heats-and-series.md#tournament-brackets).

**Nothing gets lost**: a run survives a crash of the service ([after a crash](race-control/practice-qualifying-race.md#after-a-crash)), and everything goes into one backup file, also automatically ([backup and restore](operations/backup-and-restore.md)). Spectators and drivers need no account; race control and administrators log in ([users, roles and API tokens](operations/users-and-tokens.md)). Other programs, such as a stream overlay, use the [API](reference/api.md).

## Race views

A race view for every screen, opened by link or QR code without a login, in a light or dark theme, with a winner screen when the race is over. [Race views, presets and announcements](race-control/race-views.md) shows every design light and dark.

<div class="gallery">
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-tv-dark.png" alt="The TV big screen, dark: a card per lane with position, laps, last and best lap, gap and fuel." width="180"><span>TV big screen</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-tower-light.png" alt="The timing tower, light: a row per driver with laps, last and best lap, gap and fuel, the race clock and the fastest lap beside it." width="180"><span>Timing tower</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-cockpit-dark.png" alt="The driver cockpit, dark: one lane's last lap in large digits, the recent laps, the fuel and the gap to the car ahead." width="180"><span>Driver cockpit</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-columns-light.png" alt="The driver cockpit in columns, light: one column per lane with the last lap, the recent laps, the fuel and the gap." width="180"><span>Cockpit: columns</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-sport-dark.png" alt="The sports gauges, dark: a lap time dial, a fuel gauge and a lap counter per lane." width="180"><span>Sports gauges</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-chrono-light.png" alt="The chronograph, light: a stopwatch per lane running with the lap under way." width="180"><span>Chronograph</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-vintage-dark.png" alt="The vintage board, dark: needles against the own average, fuel gauges, flip digits and a race clock." width="180"><span>Vintage board</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-phone-light.png" alt="The phone view, light: the cards of two lanes and the Chaos button." width="180"><span>Phone</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img class="upright" src="images/race-control/design-chaos-dark.png" alt="The chaos button, dark: the state of the race above one large Chaos button." width="180"><span>Chaos button</span></a>
<a href="race-control/race-views.md#gallery-of-the-designs"><img src="images/race-control/design-bracket-light.png" alt="The tournament bracket, light: quarter-finals, semi-finals, the final and the match for third place." width="180"><span>Tournament bracket</span></a>
</div>

## Hardware

1 to 16 lanes, wired to one or more devices ([Hardware](operations/hardware.md), [several devices per track profile](operations/hardware/several-devices.md)):

- **Simulator**: no track needed; keys stand in for the sensors of up to 8 lanes. [Your first race with the simulator](getting-started/first-race.md).
- **Legacy USB-Box** and **Legacy Arduino Due**: legacy controllers with their original firmware. [Legacy control units](operations/hardware/legacy.md).
- **OSRP devices**: open hardware such as the OSC firmware on an ESP32 or a Raspberry Pi Pico 2, over USB, the network or Bluetooth LE. [OSRP devices](operations/hardware/osrp.md).
- **Raspberry Pi GPIO**: the pins of the Raspberry Pi SlotPilot runs on, without a controller board. [Raspberry Pi GPIO](operations/hardware/raspberry-pi-gpio.md).
- **LED start light**: an LED strip or matrix over Adalight, e.g. with WLED. [Adalight start lights](operations/hardware/adalight.md).
- **Other controllers** can be added as connectors; the interface is documented in `crates/slotpilot-cc` of the source.

## Where next

- [Installation overview](getting-started/installation.md), then the guide for [Linux](operations/installation/linux.md), [Windows](operations/installation/windows.md), [macOS](operations/installation/macos.md) or the [Raspberry Pi](operations/installation/raspberry-pi.md).
- [Your first race with the simulator](getting-started/first-race.md): a race in a few minutes, without a track.
- [Track profiles](race-control/track-profiles.md) and [race profiles](race-control/race-profiles.md): your track and your rules.
- [Glossary](reference/glossary.md): the words SlotPilot uses.

SlotPilot is built with Rust (axum, tokio, SQLite) and a Svelte + TypeScript browser UI that the service serves itself.
