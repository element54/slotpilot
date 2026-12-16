<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.png">
    <img src="assets/logo-light.png" alt="SlotPilot – Race Control" width="560">
  </picture>
</p>

<p align="center">
  <strong>Open-source race management for slot-car tracks.</strong><br>
  Lap counting, race control and live race views in the browser – on Windows, macOS, Linux and Raspberry Pi, fully offline.
</p>

---

<p align="center">
  <img src="assets/screenshots/race-views.png" alt="SlotPilot: TV big screen, race page, lap time analysis, analog chronograph and vintage board" width="100%">
  <br><em>The TV big screen during a four-lane race with fuel; below, the race page in the browser, the lap time analysis of a saved run with its race events, and the race views analog chronograph and vintage board.</em>
</p>

## What SlotPilot does

SlotPilot is a single local service that runs on the machine wired to your track controller. Any number of browsers on the same network connect to it: one for race control, a TV for the audience, phones for the drivers. There is no cloud and nothing is loaded from the internet.

### Racing

- **Practice, qualifying and races.** Lap races and time races. Qualifying runs with all cars at once or one at a time on a single lane.
- **Consistency races.** A race profile may place the drivers by how evenly they lap instead of by distance: the smallest spread (standard deviation) of the lap times wins, the first lap left out, more laps deciding a tie; drivers with fewer than 5 laps come after all others. Time penalties add to the spread. The race views show each driver's spread and how far the last lap was off their own mean in place of the gap. It works for races in heats too, over all heats.
- **Knock-out races.** A race format of its own beside lap and time races, or the final of a race in heats: at the end of each section (every so many laps of the leader, by default 5, or every so many minutes, by default 2, pauses not counted) the driver with the fewest laps goes out (laps taken off count; on equal laps whoever completed their last lap later), warned a lap or 30 seconds before with "Danger" and a mark in every race view that follows the order. A driver out is announced, their lane loses its power at once where it has a relay of its own (elsewhere their passes no longer count and they stop by themselves), and the last one left wins; the places follow the order of going out. Fuel, pit stops, penalties and teams work as in any race; the results show the lap and time each driver went out.
- **Tournament brackets.** A race format of its own for more drivers than lanes: duels in single elimination up to the final, with a match for third place between the semi-final losers. A duel is two runs with the lanes swapped; the laps of both add up, on equal laps the shorter sum of the times to each driver's last lap wins, and a disqualified driver loses. With more than two lanes several duels run side by side on pairs of lanes; with an odd number the last lane stays unused (without power where it has a relay of its own). Drivers are seeded by the start order (by qualifying the first against the last with byes to the best, or drawn, or by hand). Race control always sees the bracket, the race views show it between duels and in a design of its own, and the result keeps it, places shared by those out in the same round (5–8 and so on). Fuel goes only from the first run of a duel to the second; penalties and teams work as in heats.
- **Mini races.** A quick race without a race profile: laps or minutes, fuel and start lights on or off, set right in race control.
- **More drivers than lanes.** Lane rotation, or heats and a final, with chosen drivers and start order. Everyone drives every lane once; from twice as many drivers as lanes nobody drives two heats in a row, and larger fields meet changing opponents.
- **Fuel.** In races and practice: consumption per lap, refuelling while the car stands over the start/finish sensor, and reminders to refuel at tank levels of your choice (20, 10 and 5 % by default). Laps on an empty tank are either not counted or penalised. In a race in heats every driver takes what is left in their tank to their next heat, unless the race profile switches that off; the final starts with full tanks.
- **Tires and rain.** Off unless the race profile switches them on, for races and practice. Tires wear by a percentage per lap; a car that stands at its refuel point for the change time (5 s by default) gets new ones, which counts as a pit stop. Laps on worn tires are not counted or cost a fixed or a rising penalty; reminders come at tire levels of your choice. Rain comes at random (by default a 20 % chance every 5 minutes, for 2 to 5 minutes) or when race control calls it, each change announced 30 s before; a tire change puts on rain tires in the rain and slicks on a dry track, laps on the wrong ones cost a penalty, and rain tires wear faster on a dry track. The views show the tires as a bar with their type and the weather on top; results keep the rain, every tire change and the fuel and tire levels lap by lap, so that a replay shows them as they were. Without a refuel point on the track both are off.
- **Consumption by driving style.** Off unless the race profile switches it on, for fuel and tire wear apart, in races and practice. Each lap uses the normal amount times a factor from its pace against the driver's own best lap of the run, or the fastest lap of all: 1.5 at that pace or faster, 0.7 from 20 % slower, linear in between (all three set in the profile). The first lap, laps with a pit stop, a pause or chaos and laps that do not count use the normal amount. The TV, phone and cockpit views show beside the tank and the tires what the last lap used, green when economical and red when thirsty, and about how many laps are left at the pace of the last three laps. Mini races always use the same every lap.
- **Start lights as in Formula 1.** Five red lights and a random hold before lights out, with tones on every display. The track power is on during the countdown, so a driver can start too early, or comes only with the start, as the race profile says. False starts are detected (a car still rolling out just after a pause makes none, for 2 s unless the race profile says otherwise), and the lights show yellow during a pause. Each display can hide them and still play their tones. Lamps wired to the outputs of the track's devices light up in step, as the track profile assigns them (several lights per device if wanted), and so do addressable LEDs (see LED start light below).
- **Race control.** Start, pause, resume, restart and abort, either discarding the run or ending it with a result. Anyone can call chaos from their phone, which pauses all lanes. Only race control can resume, except after a chaos switch: each chaos input in the track profile is a button (race control resumes) or a switch (the race goes on once every switch is off again; nothing starts or resumes while one is on).
- **Exact timing.** Lap times come from the controller's hardware timestamps (1 ms), never from a PC or browser clock. Each lane has its own minimum lap time against bounces, and race control is told when a lane's sensor keeps bouncing (more than 2 passes thrown away within 5 laps by default, set in the track profile; race profiles can turn the notice off).

### Race views

- **TV big screen, timing tower, driver cockpit (also with one column per lane) and three analog designs** (sports gauges, chronograph, vintage board) for displays, a **phone view** for each driver's own lanes, a **chaos button** filling a phone's screen, and the **tournament bracket** of a race with one. The big screen shows the car's image beside the driver's photo. Views open by link without a login. In practice and qualifying the driver views can show a **ghost lap**: a slim bar per driver fills in the time of a reference lap (the own best of the run, the own best on the track or the track record, chosen per display; off by default), with the gap at every timing point and at start/finish, green ahead and red behind.
- **Winner screen.** Once a race or a qualifying is over, every race view shows the final classification until race control goes back to setup: up to three drivers on a podium, more in a list beside the winner's card, with their cars' images and a track record beaten in the run. Between the heats of a race in heats it shows the heat's result instead, with the standings so far and who drives next, until the next heat starts. Each display can switch it off.
- **Any lane selection, light or dark theme, German or English.** A combination can be saved as a view preset and opened by link or QR code. The view chooser lists the saved views for everyone, without a login, to open them or show their QR code; a click on any QR code shows it as large as the screen allows, with the view's name and address below. Race control edits and deletes them there. Links and QR codes carry an address phones reach (see [the address for displays](#the-address-for-displays)), also when race control is open on the service machine itself as `localhost`.
- **Your track's logo** in the header of the big screen, the timing tower and the analog designs, and on the winner screen of every display, if the track profile has one. Each display can hide it.
- **Slide show while idle.** While race control is in setup and nothing is under way, the race views show after a minute (the wait is set centrally) the track's records with the best lap per lane, the last three races with podium and fastest lap, the table of each open series, highlights of the statistics (most wins and podiums this year, most laps and the most consistent driver this month) images of your own (club logo, sponsors, dates) and, while guests may sign up, the sign-up's two QR codes, one after the other, 10 seconds each by default. It goes the moment the start lights begin; winner screens stay until race control is back in setup, and during a race evening its plan stays on the displays instead. Race control chooses the slides, their order and times and uploads the images on the page Race control → Slide show; slides without anything to show are left out, and the images are part of the backup. Each display can switch it off; the phone view and the chaos button have none.
- **One screen is enough.** Logged in as race control, every race view and its winner screen show the race control buttons while the race does not run, and Enter, space and Escape start, pause and resume there as on the race page. So set the race up in one tab, switch to the big screen and run it from there. On a phone as a chaos button the buttons take the chaos button's place while nothing runs, locked for the first 3 seconds so that hasty taps on chaos hit none of them; there are no shortcuts there. Displays without a login show no buttons.
- **Spoken announcements** for fastest laps, lead changes, the final lap, low fuel and more. The voices are generated offline with Piper or eSpeak NG. Each display picks the events it announces and plays them on its own speaker; administrators choose who speaks (automatic: the service if it has a voice for the display's language, else the display's browser; only the service; only the browser, whose voices may be online ones; or off), mute single events for every display and choose the voice of each language (a Piper model or eSpeak NG) on the speech output page, where they also install Piper voices: downloaded by the service from the official Piper voice collection (`SLOTPILOT_VOICES_URL` names another), uploaded from the browser, or removed again. Words Piper reads wrong get a spelling that sounds right (“Chaos” as “Kaos” in German, for example); the texts on screen stay as they are. Drivers are called by their first name, or by the spoken name entered for them.

### Data and safety

- **Drivers and cars**, drivers with a first name and, if you like, a last name, shown smaller below it in the race views; with photos straight from the phone (also HEIC) or SVG drawings (made safe by the service), assigned to lanes before the start. Drivers and saved teams may have a winner melody of their own (MP3, OGG or WAV, at most 2 MB) that the race views play instead of the fanfare when they win, for at most 15 seconds; each display may switch own sounds off.
- **Teams.** Saved teams, or several drivers put together on a lane, share a car; race control hands it to the next driver during practice and races, or the service does on a plan with a spoken warning and a countdown; the race profile sets what happens at a change and rules for stints and shares, warned or punished; teams also race in heats, e.g. an endurance race in sections with lane changes and the standings after each section, and every lap counts for the driver who completed it, in results and records.
- **Track and race profiles** are plain JSON files with JSON Schemas. Edit them in the browser or by hand, and share them with other clubs. A track profile may have a logo, kept as an image file beside it and embedded in its download. A track profile lists the devices the track is wired to (up to 16), each sensor, relay, button and lamp naming the device it is on; one is the main device, whose clock times the race. Every device is connected on its own, e.g. a controller with the lap sensors and a relay board for the track power, and race control shows each one's state. Each device says what its loss does in a race: pause it, or only warn (a device switching track power must pause); a run starts only while the main device and every pausing device are connected. Sensors that time laps (start/finish, refuel points, timing points, speed traps) may be on any device, e.g. each timing point of a lane on another one; only a speed trap's two sensors and a refuel zone's entry and exit must be on one device. SlotPilot matches every other device's clock to the main device's from samples it takes while talking to the device (exact for the simulator, with every poll of the Legacy Arduino Due, at least once a second for an OSRP device), and puts their times on the race clock; until a device's clock is matched, a few seconds after it connects, what it reports counts as of when it arrives, and a run does not start while a connected device with timing inputs is still being matched. A Legacy USB-Box other than the main device is matched only to about ±30 ms, which the track profile editor warns of. Race control and the track test show each device's clock and how closely it is matched, with a warning above ±5 ms. A timing point reported only after the car's next pass at start/finish is not counted. No two devices may share a connection. No device switches its outputs off on its own when its connection is lost: a legacy board used for relays keeps them as they were, and so does an OSRP device until a chaos input wired to it fires. Track profiles of the first format (one controller instead of a list of devices) are no longer read; create them anew.
- **Results** of every finished run with all lap times, viewable by everyone. They can be printed or exported as JSON or CSV. Every result rates each driver's consistency: the standard deviation of the lap times, leaving out the first lap, pit stop, pause and chaos laps and laps more than 50 % slower than the driver's median (administrators set the threshold under Admin → Settings → Results; it applies to every result, also older ones), rated from 5 laps.
- **Lap time analysis** of every saved run: a lap time chart, statistics with the consistency rating, the most consistent driver and the run's race events. It is a page of its own, not a race view, and opens from the results and the event log.
- **Certificates** for every saved result: one A4 page per driver or team, in five designs (classic, motorsport, minimal, retro poster, kids), places 1–3 chosen at first, printed or saved as PDF by the browser. Event, place, date and the line under the signature are filled in from the result; race control can change them, and they stay with the result for a reprint. The design printed last is offered first. Every design shows the track's logo, the motorsport design also the driver's photo and the car's image, as they are when printing; what is missing leaves no gap.
- **Records.** The track record and the best lap of each driver, car and lane on every track, worked out from the saved runs. `GET /api/records/ghosts?track=<id>` gives the track record and each driver's best lap there with their sector times, the laps the ghost drives against. A lap that beats the track record is announced during the run.
- **Statistics** of drivers, cars and saved teams, for everyone: races, wins, podiums, disqualifications and laps, the best lap on each track and how it developed race day by race day, a driver's consistency over time, and two drivers compared (duel record, figures side by side, both best lap developments in one chart); filtered by period and track, worked out from the saved runs, so corrections, penalties and deleted results count at once.
- **Race series.** A driver series or a team series of saved teams with planned rounds (name, date, track) and a calendar. Each round counts one race (a single race, or the overall result of a race in heats) and may count a qualifying for the pole. Points by place from a template (Formula 1, linear, club) or saved templates of your own, editable per series; bonuses for the fastest lap, the pole and taking part; dropped results; disqualified entries score nothing and those behind move up; a tie-break of your choice. Results go to the series and round chosen in setup, or are assigned afterwards from the results page; the winner screen shows the new series standing. A series page for everyone shows the table with rounds as columns and dropped results struck through, prints it, exports it as CSV or JSON (`schemas/slotpilot.series.v1.schema.json`) and prints certificates for places 1–3. Results exported by another SlotPilot can be imported into a series (drivers matched by name); they count for the series and the statistics, but not for the records. A closed series is read only.
- **Race evenings.** A template lists the sections of an evening in order, each practice, qualifying or race under a race profile (any race format: laps, time, heats, knock-out, tournament bracket, consistency race; several races per evening). Race control begins an evening from a template in setup; the drivers chosen there drive every section, and drivers can be added or removed before each one. Back in setup after each section, the next one is set up (a race after a qualifying starts in its order), and race control and the race views show what comes next and the plan; race control still starts each section, and may skip or repeat one (the new result replaces the old) or finish the evening early. The evening is kept in the database, so it goes on after a crash or on another day until it is finished. Its overview, a page for everyone, has a row per driver: the place in the final race, the other sections as columns linking to their results, pole, the best lap with the fastest lap of the evening marked, and what is missing; it prints, exports as CSV or JSON (`schemas/slotpilot.evening.v1.schema.json`) and prints certificates with the place, pole and fastest lap (places 1–3 ticked). With a series chosen in setup, the final race and the qualifying before it go to the series round.
- **Who did what.** The event log of a run names who started, paused or ended it and who gave or took back a penalty or correction; these names are public like the result itself and are in its exports. A separate log, for race control and administrators only, keeps all of race control's commands with time, user and details, also of runs thrown away and results deleted. Administrators set how long its entries are kept (without a limit by default).
- **No lost races.** Every run is journaled. After a crash, race control continues the run where it stopped, paused.
- **Backup and restore** of everything in one ZIP file, also automatically every day or week and after races, into the data folder, onto a USB stick or a mounted network drive, and import and export of profiles, drivers and cars. Data, backups and drivers files from versions with one name per driver are taken over: the last word becomes the last name.
- **Guests sign themselves up by QR code.** Race control opens the sign-up on the page Race control → Sign-up for some hours (4 by default) or closes it again. Guests scan two QR codes, side by side and numbered: first the Wi-Fi (its name and password set by an administrator on the same page), then the sign-up page, where they enter their first name, if they like a last name, a spoken name and a photo from the phone's camera, and their car: one from the list, a new one with maker, model and photo, or none. Race control sees how many sign-ups wait and accepts each (a new driver, and the new car), merges it with a driver of the same name (case and extra spaces do not count) or rejects it; choosing the driver for a lane in setup then puts their car on it. The phone remembers its sign-ups and shows whether they were confirmed, then with a link to the phone view. The codes show as a slide of the slide show while the sign-up is open and on a printable A4 notice with the network's name and password written out. Each opening has a new random key, so links and notices of an earlier one stop working; at most 30 sign-ups an hour in all and 5 per device are taken, and photos are checked as driver photos are.
- **Users and roles.** Administrators and race control log in. Spectators and drivers need no account. Where everyone at the track may run races anyway, administrators can open race control to everyone without a login (Admin → Settings → Login, off by default): then every device that reaches the service, and every program using the API without a token, has race control's rights over races, penalties, results, race profiles, drivers and cars, and its commands are logged as given without a login. The admin area stays protected, logging in still works, and a login keeps its own role. Passwords are hashed with Argon2id, and a forgotten password can be reset from the command line.

### Hardware

- **Simulator** built in: the whole system works without any track hardware, with keys 1–8 standing in for the sensors of its 8 lanes.
- **Legacy Arduino Due** (32 inputs / 15 outputs) over USB, chosen in the track profile, with lap sensors, track power relays and chaos buttons. Chaos inputs are debounced (30 ms). Tested against an emulator so far, not yet on a real track.
- **Legacy USB-Box** (8 inputs / 8 outputs, 12 / 4, 16 inputs or 16 outputs), chosen in the track profile and found by itself (with several boxes, by its box number), with the same features as far as its inputs and outputs go. Tested on a real box on Linux (connector test and an evening of races with refuelling and chaos); Windows and macOS are still to come.
- **OSRP devices** (the Open Slot Racing Protocol, specified in `osrp/`, e.g. the OSC firmware on an ESP32 or a Raspberry Pi Pico 2) on a serial port, over the network (named by address, or by their uid and found by mDNS) or over Bluetooth LE (named by their uid and found by a scan; see below). SlotPilot speaks the specification as of its commit `94d7838`: it greets the device, checks that it is the one the track profile names, configures its pins for the track (the outputs' off levels from the track profile, its chaos inputs switching the outputs off in the device itself) and switches every output off before the race begins. The device keeps its outputs and its configuration when the connection breaks, so SlotPilot goes on without the race noticing after a short break, after a crash of the service or when another connection of its own took over, and configures the device anew only when its configuration differs; it ends with `BYE` whenever it stops in order and its own configuration is in force, also for a restart: the device switches its outputs off, ends the configuration and goes back to its own operation, and SlotPilot configures it anew when it is back. A device with a configuration of another program is configured anew for the race and race control says so; so does it when the device held SlotPilot's configuration for other wiring. A device that runs a firmware of an older OSRP (one that still had sessions and keys) is recognised and named so: update it over USB with the firmware's own tool. The OSRP devices page (`/osrp-devices`, administrators only) lists every OSRP device of the chosen track profile first and shows what each says about itself and the settings it describes (the settings of the OSC firmware in the UI's language), changes them, names and restarts it, lists the other OSRP devices found (USB ports with what their USB chip says, devices announced on the network, a Bluetooth search; listing connects to no device, so whether an OSRP device answers on a USB port shows once it is opened) to manage them too, e.g. to set up a spare (a device that holds another program's configuration is left as it is), and updates its firmware from an image file uploaded in the browser, over a USB cable only (checked against the device first, including the board an OSC image is made for and that it speaks this OSRP, with progress, begun again if the connection breaks; the device then runs the new firmware on trial and keeps it after a minute of a good connection, which the page waits for; a device that comes back with its old firmware, or restarts meanwhile, is reported as rolled back); never during a run, and nothing starts while an update runs. Coming from a SlotPilot of the earlier OSRP, the device keys and sessions it kept are dropped with its database's update, and every OSRP device needs a firmware of this OSRP, put on over USB with the firmware's own tool. Tested against the specification's test vectors and fake devices; the earlier OSRP was tested on a real board (the OSC firmware on a Waveshare ESP32-S3-ETH-8DI-8RO, on Linux, over USB, Wi-Fi and Bluetooth LE), the simplified one not yet.
- **Raspberry Pi GPIO**: the pins of the Raspberry Pi SlotPilot itself runs on (Pi 3, 4, 5 and Zero 2 W with a 64-bit system), without any controller board: lap sensors, refuel and timing points, speed traps and chaos buttons as inputs, track power relays and start lights as outputs, on GPIO 2 to 27. Times come from the Linux kernel, which stamps each change of a pin. See [below](#the-raspberry-pis-own-gpio-pins) for the wiring, and for what happens to the track power after a crash. Tested with fake pins so far, not yet on a real Raspberry Pi.
- **LED start light**: a strip or matrix of up to 1024 addressable LEDs on a board that speaks the open Adalight protocol on a serial port, e.g. a microcontroller with WLED. It is a device of its own in the track profile, beside any main device (the simulator too), and by default its loss only warns. The LEDs are given to the lamps (red 1 to 5, green, yellow) in the editor by click or drag on a picture of the strip or matrix; at first the reds share it in five equal areas, green and yellow light them all. Brightness is set from 1 to 100 %. The speed goes up to 2 Mbit; SlotPilot can switch WLED (as far as its rates go: not 250000 and 2000000) to a faster one each time it connects, and the editor shows how long a picture takes to send. The track test lights each lamp alone. Not tested on real hardware yet.
- **Other controllers** can be added as connectors; the interface is documented in `crates/slotpilot-cc`.
- 1 to 16 lanes (up to 8 on the simulator).

SlotPilot is built with Rust (axum, tokio, SQLite) and a Svelte + TypeScript browser UI that the service serves itself.

## Getting started

Download SlotPilot for your system from the [releases](https://github.com/element54/slotpilot/releases):

| System | File | Guide |
|---|---|---|
| Windows 10 and 11 | `SlotPilot-…-windows-x86_64-setup.exe` | [Windows](#windows) |
| macOS 11 and later | `SlotPilot-…-macos-apple-silicon.dmg`, for older Macs `…-macos-intel.dmg` | [macOS](#macos) |
| Debian 12, Ubuntu 22.04 and later, with a desktop | `slotpilot_…_amd64.deb` and `slotpilot-desktop_…_amd64.deb` | [Debian and Ubuntu](#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) |
| Raspberry Pi OS (64-bit, bookworm and later) | the same two, `…_arm64.deb` | [with](#debian-ubuntu-and-raspberry-pi-os-with-a-desktop) or [without](#as-a-system-service-without-a-desktop) a desktop |
| Other Linux desktops | `SlotPilot-…-x86_64.AppImage` or `…-aarch64.AppImage` | [AppImage](#appimage) |
| Arch Linux | built from the PKGBUILD in this repository | [Arch Linux](#arch-linux) |
| Any of them, without installing | `slotpilot-v….tar.gz` or `.zip` | [Archives](#archives) |

Start **SlotPilot** from the menu. It [sits in the tray](#in-the-desktops-tray) (the menu bar on macOS), runs the service, which opens the start page (race control) in the browser once it has started, as long as the [browser setting](#opening-a-browser-after-the-start) says so (the default); the tray's menu opens it again: http://localhost:8080, or the machine's address from another device on the network. On the first visit the browser shows only a setup page that creates the first administrator.

Nothing starts by itself when you log in unless you switch it on, in the tray's menu or in the Windows installer. The programs are not signed with a paid certificate, so Windows and macOS warn at the first start; the guides say how to open them. `SHA256SUMS` in each release lets you check what you downloaded.

### Windows

1. Open the installer. SmartScreen says "Windows protected your PC": choose **More info**, then **Run anyway**.
2. It installs for your user only and needs no administrator rights. Tick "Start SlotPilot when I log in" if you want that.
3. When the Windows firewall asks at the first start, allow access in private networks, so that phones and displays reach SlotPilot. Without the right to allow it, SlotPilot works on this computer only.

To update, open the installer of the new version: it ends SlotPilot first and keeps the data. During a race SlotPilot asks before it ends; if you decline, nothing is installed.

### macOS

1. Open the disk image and drag **SlotPilot** to **Applications**.
2. Open it there. macOS says that it could not verify SlotPilot: choose **Done**, then open System Settings → Privacy & Security, scroll to the message about SlotPilot, choose **Open Anyway** and confirm. (Up to macOS 14, right-click the app and choose **Open** instead.) Or remove the mark of the download in the Terminal: `xattr -dr com.apple.quarantine /Applications/SlotPilot.app`.
3. Allow the access it asks for: the local network, to reach controllers and start lights on it, and Bluetooth, the first time a track uses it.

To update, quit SlotPilot in the menu bar and replace the app. Since the app is not signed with a certificate, macOS may take the new version for another app and ask for the access again.

### Debian, Ubuntu and Raspberry Pi OS with a desktop

Install both packages, the service and the program in the tray:

```sh
sudo apt install ./slotpilot_*.deb ./slotpilot-desktop_*.deb
```

An update is the same command with the new files; SlotPilot goes on running as it is until you quit and start it again. The service runs as your user while you are logged in; the [system service](#as-a-system-service-without-a-desktop) that comes with the package stays off. For controllers on a serial port add yourself to the group `dialout`, see [access to the controller](#access-to-the-controller-on-linux).

### AppImage

Make the file executable (in its properties, or `chmod +x SlotPilot-*.AppImage`) and open it. It needs FUSE (`fusermount3`, package `fuse3`), which desktops usually have; without it, start it with `--appimage-extract-and-run`. Put it where it can stay before you switch on the start at login. An AppImage cannot set up the [rights to open the controller](#access-to-the-controller-on-linux), so do that by hand. `./SlotPilot-….AppImage slotpilot-server …` runs the service without the tray, e.g. `slotpilot-server reset-password <user>`.

To update, quit SlotPilot and replace the file.

### Arch Linux

```sh
git clone https://github.com/element54/slotpilot.git
cd slotpilot/packaging/arch
makepkg -si
```

This builds the commit checked out and installs `slotpilot` (the service, with a systemd unit that stays off) and `slotpilot-desktop` (the tray).

### As a system service, without a desktop

For a Raspberry Pi or another machine at the track that runs SlotPilot all by itself, on Debian, Ubuntu or Raspberry Pi OS:

```sh
sudo apt install ./slotpilot_*.deb
sudo systemctl enable --now slotpilot       # start it now and whenever the machine starts
```

Then open `http://<the machine's address>:8080` in a browser on another device. The installation itself starts nothing.

- **Settings** are in `/etc/default/slotpilot`: the address (`SLOTPILOT_ADDR`, also with a port such as 80), options such as `-v` (`SLOTPILOT_OPTIONS`) and the speech programs. Restart the service after a change: `sudo systemctl restart slotpilot`.
- **Log**: `journalctl -u slotpilot`.
- **Restart and stop** on the service page in the browser work: after a stop it stays stopped until `sudo systemctl start slotpilot` or the next start of the machine. After a crash it starts again by itself.
- **Rights**: it runs as the user `slotpilot`, which the installation puts in the groups `dialout` (serial ports), `plugdev` (the USB box), `gpio` (the Raspberry Pi's pins) and `bluetooth`, as far as they exist. If you install BlueZ later, add it with `sudo adduser slotpilot bluetooth`. The unit closes most of the system to the service; home folders can only be read, and it writes only below `/var/lib/slotpilot`.
- **Updates** never restart it, since a race may be on: install the new package, then restart SlotPilot when it suits you. The package also keeps `needrestart` from restarting it after other updates.
- **Forgotten password**: `sudo -u slotpilot env SLOTPILOT_DATA_DIR=/var/lib/slotpilot slotpilot-server reset-password <user>`.

On Arch Linux the package `slotpilot` brings the same unit. Do not switch the system service on where you use SlotPilot in the tray: only one of them can listen on the port.

### Archives

The archives hold both programs and need no installation: unpack one and start `slotpilot-tray` for the tray or `slotpilot-server` for the service in a console. The browser UI is built into the service. On macOS, remove the mark of the download first: `xattr -dr com.apple.quarantine <folder>`.

### Where the data is

Drivers, cars, profiles, results and settings are in one folder, with the log files of the tray in `logs` in it ("Open data folder" in the tray's menu). `SLOTPILOT_DATA_DIR` sets another one.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\SlotPilot` |
| macOS | `~/Library/Application Support/SlotPilot` |
| Linux | `~/.config/slotpilot` |
| The system service | `/var/lib/slotpilot` |

To move it to another computer or from the desktop to the system service, use the backup page (admin section) instead of copying the folder.

The service also backs up by itself, every day at 3:00 unless set otherwise on the backup page: into `backups` in the data folder, or into a folder of your choice such as a USB stick or a network drive the system has mounted (`/mnt/nas`, `E:\Backup`, `\\nas\backup`; SlotPilot does not connect to network drives itself). It never backs up during a run, catches up on a backup missed while the computer was off at the next start, keeps the newest 10 of its own backups (`slotpilot-auto-<time>.zip`) and deletes nothing else. Race control shows a notice when the last automatic backup failed, e.g. because the USB stick was not plugged in, or is more than 7 days old. The system service on Linux may only write to its data folder; for another folder, allow it with `sudo systemctl edit slotpilot` and the lines `[Service]` and `ReadWritePaths=/mnt/nas`.

### Uninstalling

Uninstalling keeps the data; only on Windows you are asked whether to delete it too. To delete it elsewhere, delete the [folder](#where-the-data-is) afterwards.

- **Windows**: Settings → Apps → Installed apps → SlotPilot → Uninstall. This also switches off the start at login.
- **macOS**: switch off the start at login in the menu, quit SlotPilot and move the app to the trash. If you forgot the first, delete `~/Library/LaunchAgents/io.github.element54.slotpilot.plist`.
- **Debian, Ubuntu, Raspberry Pi OS**: quit SlotPilot, then `sudo apt remove slotpilot-desktop slotpilot`. Not even `apt purge` deletes the data; it says where the data of the system service is and how to delete it.
- **Arch Linux**: `sudo pacman -Rns slotpilot-desktop slotpilot`.
- **AppImage**: switch off the start at login in the menu, quit SlotPilot and delete the file.

On Linux an entry for the start at login that is left over does nothing; it is `~/.config/autostart/slotpilot-tray.desktop`.

### Building it yourself

You need Rust, pnpm and [mdBook](https://rust-lang.github.io/mdBook/) 0.5. The OSRP specification and its test vectors come in as a Git submodule (`osrp/`, from [element54/osrp](https://github.com/element54/osrp)), so clone with `--recurse-submodules`, or run `git submodule update --init` in a clone made without:

```sh
git clone --recurse-submodules https://github.com/element54/slotpilot.git
cd slotpilot
pnpm --dir ui install
pnpm --dir ui build                          # the UI, built into the binary below
mdbook build docs/user                       # the handbook at /docs, built in as well
cargo build --release -p slotpilot-server    # target/release/slotpilot-server
cargo build --release -p slotpilot-tray      # target/release/slotpilot-tray, if wanted
```

The scripts in `packaging/` make the packages from it; they build the handbook with mdBook 0.5.4, which `packaging/mdbook.sh` downloads (checked by its checksum) and whose path it prints: `"$(packaging/mdbook.sh)" build docs/user`.

### In the desktop's tray

`slotpilot-tray` runs SlotPilot from the tray (the menu bar on macOS), without a console. It starts `slotpilot-server`, which it looks for in its own folder and then in `PATH`, and ends it when it ends itself, also after a crash or when you log out.

Its menu shows whether the service runs, opens race control, names the address for phones as the service says it (see [the address for displays](#the-address-for-displays); a click opens the view chooser there, which shows links and QR codes), opens the folders of the log files and the data, switches the [logs](#logs-in-the-tray) and the start at login on and off, restarts the service and quits. During a run, restarting and quitting ask first. When an administrator stops the service on its page, the tray stays and offers to start it again. After a crash it starts the service again once, not a second time within ten minutes. A service that already runs at the address and was not started by the tray is left alone: the tray opens it in the browser but does not restart or end it.

The tray hands its environment to the service, so `SLOTPILOT_ADDR` and `SLOTPILOT_DATA_DIR` work as without it. The log files of both are in `logs` in the data folder. Starting the tray a second time opens race control; `slotpilot-tray --quit` ends the one that runs and waits for it (exit code 1 if it goes on, e.g. because of a run).

On Linux the desktop must show tray icons (StatusNotifierItem), as KDE Plasma does; GNOME needs the extension "AppIndicator and KStatusNotifierItem Support". Without it the service runs all the same, and a notification says so; starting SlotPilot again opens race control. On Windows and macOS the tray has been tested by automatic tests only so far.

#### Logs in the tray

Two entries of the menu choose what the service writes to the folder `logs`:

- **Server log** (on at first): what the service does, as with [`--log-dir`](#log-files).
- **Connector log** (off at first): everything said with the track controllers, as with [`--controller-log`](#controller-log), e.g. to find out why one misbehaves. It takes several megabytes per hour; the simulator writes nothing. Files older than 30 days are deleted. Copy a recording you want to keep to another folder.

Both act at once, also during a race: the service goes on and the controllers stay connected. The choice is kept for the next start, in `tray/settings.json` in the data folder; it belongs to this computer and is not in a backup. The check mark shows whether the service really writes the log. If it cannot, e.g. because the disk is full, a message says so and SlotPilot goes on without that log. The entries are greyed out while a service runs that the tray did not start. What the service warns of on its console, and why it crashed, is always kept in `service-errors.txt`.

### Opening a browser after the start

Administrators choose under Admin → Settings → Browser settings what the service opens once it has started: nothing, the start page (the default, also for an installation that never saved this setting), or a saved view. It opens in the default browser of the machine the service runs on (`xdg-open` on Linux, `open` on macOS, the URL handler on Windows); on a machine without a display this fails and is only logged. A saved view that was deleted since opens the start page instead. Start the service with `--no-browser` to open nothing whatever the setting says, e.g. while developing; the system service (`slotpilot.service`) does so. The tray starts the service without it and opens nothing itself when it starts, also at login: the setting decides.

### The address for displays

Phones and displays open race views by links and QR codes, which need an address of the service that they reach. Administrators choose it under Admin → Settings → Network:

- **Automatic** (the default, also for an installation that never saved this setting): the service works out its address on the local network from the address it listens on (`SLOTPILOT_ADDR`) and the computer's network interfaces, preferring the one it uses towards other networks and leaving out those of virtual machines, containers and VPNs. It looks again whenever asked, so a changed network shows. The view chooser uses it only when it is open on the service machine itself (`localhost`, `127.*`, `::1`); opened from another device, its links keep the address that device used. When the service listens on this computer only (`127.0.0.1`) or the computer is on no network, there is no such address: the view chooser and the network page say so.
- **Fixed address**: always used, e.g. `http://192.168.1.20:8080` or a host name in the home network such as `http://slotpilot.local:8080`. It is `http://` or `https://`, a host name or IP address and maybe a port, nothing else; without a scheme `http://` is taken.

The network page shows the address worked out right now, to compare. The tray's entry for phones uses the same address; a service started by another program, or an older one, leaves the tray to work it out itself.

### Console log

The service prints the address it listens on and writes warnings and errors to the console (stderr). Start it with `-v` to see what happens as well (which controller was found, connected or lost and why, logins, race control's commands), `-vv` for details such as every pass from the track, and `-vvv` for everything, such as every change at the controller's inputs and outputs, including the libraries it uses. `RUST_LOG` overrides this, e.g. `RUST_LOG=slotpilot_server=debug,warn`. A pass that took more than 200 ms to show on a display is always logged as a warning; administrators see these times per display on the page for testing the track profile.

### Log files

With `--log-dir <folder>` the service also logs to a file per day there (`slotpilot.<date>.log`, the date in UTC); files older than 30 days are deleted. Without `--log-level` the file gets everything SlotPilot logs, and what the libraries it uses log at info level; `--log-level` sets a level (`error`, `warn`, `info`, `debug`, `trace`) or a list of targets such as `info,slotpilot_cc_legacy=trace`. The console keeps its own level from `-v` and `RUST_LOG`.

### Stopping and restarting the service

Ctrl-C, `SIGTERM` or `SIGHUP` (the terminal it runs in closed) stops the service gracefully: it takes no new connections, lets answers under way go out and closes the track controllers, so an OSRP device gets `BYE`, switches its outputs off and is free at once. Administrators also stop and restart it on the service page in the browser (admin section, tools), which shows how it runs (version, start time, uptime, address, data and log folders, system, memory use) and the last lines of its console log, live and as a download. A stopped service can only be started again on its computer. A run under way is interrupted by either and offered for recovery at the next start.

While a run is under way (from the start lights until race control is back in setup, a pause included) the service keeps the computer it runs on from going to sleep: on Linux with a logind inhibitor lock (`systemd-inhibit --list` shows it), on Windows by telling the system it is in use, on macOS with a power assertion. The display is not kept on by it; race views in a browser keep their own screen awake. Where the system does not allow it, the run goes on and the log says so once.

A restart is left to a supervisor if there is one: with the environment variable `SLOTPILOT_SUPERVISED=1` (`slotpilot-tray` and the packages' systemd unit do; set it for a unit or similar of your own that restarts the service), the service ends with exit code **75** and the supervisor starts it again; restart it on that code, e.g. with `Restart=on-failure` and `RestartForceExitStatus=75` in a systemd unit. Without the variable the service starts itself again with the same arguments: on Linux and macOS it replaces itself in the same process (so it also works under systemd without the variable), on Windows it starts a new copy and ends. A stop always ends with exit code 0. On starting, the service waits up to 5 seconds for its address while another program still holds it.

### Controller log

To keep a record of everything said with the track controller during a race, start the service with `--controller-log <folder>`. Each start writes a new file there, named after the start time in UTC, with one line per entry separated by tabs: the time on the computer, the controller's clock in milliseconds, and the text, which starts with the id of the track profile's device it is about (`[relays] …`). The text is either the bytes sent (`→`) and received (`←`) in hex or what the service made of them: connected, passes, input changes, chaos buttons, lost events, the clock samples taken (device time and round trip) and why a connection ended. A file begun while devices are connected (see [the tray](#logs-in-the-tray)) first names them (`connected already`). Since the controller is asked several times a second even when nothing happens, expect several megabytes per hour. The simulator writes nothing. The service never deletes files in a folder given with `--controller-log`; only the tray's own are deleted after 30 days.

### Access to the controller on Linux

The service needs the rights to open the controller. For the Legacy Arduino Due or an LED start light on a serial port, add the user that runs the service to the `dialout` group (`uucp` on Arch Linux), e.g. `sudo usermod -aG dialout $USER`, and log in again. The Legacy USB-Box needs a udev rule. The Debian and Arch packages bring it, and set up the rights of the [system service](#as-a-system-service-without-a-desktop); otherwise install it, e.g. as `/etc/udev/rules.d/70-slotpilot.rules`:

```
SUBSYSTEM=="usb", ATTR{idVendor}=="04d8", ATTR{idProduct}=="0f01", MODE="0660", GROUP="plugdev", TAG+="uaccess"
```

Then run `sudo udevadm control --reload` and plug the box in again. `TAG+="uaccess"` lets the user logged in at the machine open it; a service that runs as another user, e.g. on a Raspberry Pi without a desktop, needs to be in the group the rule names (`plugdev` on Debian and Raspberry Pi OS; elsewhere pick a group that user belongs to). Without the rule, race control says that the service may not open the device. On Windows the box must use the WinUSB driver, as the box's original setup installs it; macOS needs no setup.

The list of serial ports in the track profile editor and the connector test offers each USB port under its kernel name (e.g. `/dev/ttyACM0`) and, right below it, under its link in `/dev/serial/by-id` (e.g. `/dev/serial/by-id/usb-Raspberry_Pi_Pico_E6614103E7-if00`). The kernel name can change when boards are plugged in again or in another order; the by-id name stays the same, so it is the better choice for a track profile.

### The Raspberry Pi's own GPIO pins

Choose "Raspberry Pi GPIO" for a device on the track profile's devices tab; it is offered only when the service runs on a Raspberry Pi (a track profile that has such a device can be edited anywhere, but only connected there). A track has at most one. Pins are named by their GPIO (BCM) number, not by their place on the header.

- **Rights**: the user that runs the service must be in the group `gpio` (Raspberry Pi OS puts its first user there): `sudo usermod -aG gpio <user>`, then restart the service.
- **Levels**: the pins take 3.3 V at most and can only drive a relay board or a transistor, never a relay coil or a lamp directly. An input active when low is pulled up, one active when high is pulled down, so a plain contact to ground or to 3.3 V needs no resistor.
- **Pins with a second job**: GPIO 2 and 3 (I2C, with a fixed pull-up, so as inputs only for contacts active when low), 7 to 11 (SPI), 14 and 15 (serial console). Use them only with that function switched off (`raspi-config`); a pin that a driver or another program holds is reported with its number. GPIO 0 and 1 are not offered.
- **No watchdog**: SlotPilot switches the outputs off when it connects, disconnects, stops, restarts or ends with an error it can still handle. If it is killed (`kill -9`, out of memory) or the system hangs, nothing does: on Raspberry Pi OS a pin keeps its last level, so **the track power may stay on**. No resistor helps against that; keep a switch within reach that cuts the track power by hand. An OSRP device keeps its outputs too when SlotPilot is gone, but a chaos button wired to it switches them off in the device itself.
- **While the Pi starts**, until the service connects, the pins are inputs and only their pull resistors hold them. Use a relay board that stays off while its input is open, and for safety add a resistor (e.g. 10 kΩ) from each relay pin to the level that means off: to ground for relays that switch on at high, to 3.3 V for those that switch on at low.

### OSRP devices over Bluetooth LE

SlotPilot never pairs a device itself: pair it once in the operating system, then choose "OSRP (Bluetooth LE)" for a device on the track profile's devices tab, press **Search** and take the device by its uid (or type the uid). The search runs only when asked, for a few seconds, and never while a run is under way; it reads each device's uid from what the device advertises and connects to no device; a device that does not advertise its uid is listed as found but cannot be chosen, unless SlotPilot reached it before (then it is known by what it answered). The service then finds the device by its uid alone (never by its name or address), reconnects after a short break without the race noticing, and otherwise tries again every few seconds. Race control says what is wrong: Bluetooth not available, no device with the uid in range, or the device refusing the encrypted connection, which means it is not paired with this computer or its bond was cleared at the device.

Before pairing, open the device's pairing window as its firmware documents (e.g. a short press of a button); a device with no bond yet takes one anyway. The device advertises as `OSRP <name>`, or `OSRP <uid>` without a name.

- **Raspberry Pi and Linux without a desktop**, with `bluetoothctl` (package `bluez`):

  ```
  bluetoothctl
  power on
  agent NoInputNoOutput
  default-agent
  scan le
  # wait for "OSRP …" and note its address, e.g. 7C:1F:0A:93:D2:E4
  scan off
  pair 7C:1F:0A:93:D2:E4
  trust 7C:1F:0A:93:D2:E4
  quit
  ```

  The service talks to BlueZ over D-Bus; a service running as a user without a desktop session needs to be in the `bluetooth` group (Debian, Raspberry Pi OS). `bluetoothctl info <address>` shows `Paired: yes` and `Bonded: yes` once it worked.
- **Linux with a desktop**: the Bluetooth settings, "add device", then the `OSRP …` entry.
- **Windows**: Settings → Bluetooth & devices → Add device → Bluetooth, then the `OSRP …` entry.
- **macOS**: the first connection asks for Bluetooth permission for the program (or the terminal it runs in); allow it under System Settings → Privacy & Security → Bluetooth. Bluetooth LE devices like this one often do not show in the Bluetooth settings; macOS then asks to pair when SlotPilot first connects, which needs the pairing window open at the device.

When the device's bond was cleared at the device (e.g. by holding a button, as its firmware documents), remove the device in the operating system too (`bluetoothctl remove <address>`, "Remove device" on Windows, "Forget this device" on macOS) and pair it again.

## API for other programs

Everything the browser UI does goes through an HTTP API under `/api/` and a WebSocket at `/ws`, and other programs may use both: a scoreboard, a stream overlay, a timing tower of your own, a bot that starts races. The API is described as OpenAPI 3.1: every running service serves the specification at `/api/openapi.json` and a browsable Swagger UI at `/api/docs` (offline, built into the program), and a copy is checked in as [`schemas/openapi.json`](schemas/openapi.json), from which you can generate a client. The WebSocket's messages are components of the same specification (`ServerMessage`, `Command`), and its info text says what goes which way.

**Logging in.** Reading what anyone may see without a login (the run under way, results and their exports, records, statistics, race series and race evenings and their exports, what the slide show of the race views shows (`GET /api/slideshow`) and its images, driver photos, car images, winner melodies and track profile logos, view presets, the address for displays (`GET /api/display-address`), about, the specification) needs nothing; so does a guest's sign-up (`GET`/`POST /api/signup?key=`, `GET /api/signup/status?token=`, `GET /api/signup/wifi-qr?key=`), which needs the key of the sign-up open instead. Everything else needs a login with a sufficient role, unless an administrator has opened race control to everyone (see Users and roles above); then a request without a login has race control's rights (`GET /api/me` answers `open_race_control: true`), and so has a WebSocket without one, unless it was opened from a page of another site. Programs use an API token: an administrator makes one on the page Admin → API tokens (`/api-tokens`) with a name, a role (administrator or race control) and an expiry, and copies its secret, which is shown only once. Send it as `Authorization: Bearer sp_…`; the program then has the token's role. A token cannot change a password or manage tokens (`login_only`), and a revoked or expired one counts no more from the next request on. Pages from other sites may read the public endpoints in the browser (CORS, without cookies). Pages from web addresses an administrator allows on the API tokens page (e.g. `http://overlay.local:3000`) may call every endpoint in the browser, but only with an API token, never with the browser's login; everything else is only for programs and for the service's own pages.

**Stability.** Each operation says in `x-stability` how far you may rely on it. `stable`: what other programs may build on; from version 1.0 on it changes in ways that break them only with a new major version, announced before. `experimental`: still taking shape; it may change or go in any release. Versions follow SemVer; before 1.0.0 a breaking change of a stable operation comes with a new minor version.

**Errors.** Every error answer carries a JSON body `{"error": code}`, e.g. `{"error": "unauthorized"}`. Each code has exactly one HTTP status: 400 for a request the service cannot read or take, 401 without a valid login, 403 for a role too low or a request from a page of another site, 404 for something that does not exist, 409 when the race's state does not allow it (`not_allowed`), 413 for a body too large, 429 after too many failed logins (with `retry_after_s` and `Retry-After`). The component `ErrorCode` lists every code with its status and meaning, and each operation lists the codes it may answer.

**Live data over the WebSocket.** Connect to `ws://<host>:8080/ws`. The service sends JSON text messages, told apart by `type`: first a `status` (what changes rarely: the track profile's devices, their connections and clocks, speech settings, profiles to choose from, the mini race, penalty rules, a run interrupted by a crash, whether guests may sign up and how many sign-ups wait), then a `snapshot` (the race as it stands: state, track and lanes, standings, start lights, track power, penalties, …). After that a `snapshot` follows every change and ten times a second while a run is live; `status` comes again only when it changes (and with a fresh snapshot if your client was too slow and missed messages), so keep the last one. `announcements` lists the race events (laps, best laps, lead changes, the finish, …) after the snapshot that shows them, as data: a program makes its own texts. `replay` comes while race control plays a saved run on every display (on connecting too, and ten times a second while it plays; `null` once it ends): its `snapshot` is what the race views show in place of the race, with where it stands, its length, speed and whether it is paused, and its `events` are the replay's race events since its last message (`announcements` stays about the race). A client that wants to replay a saved result for itself connects to `/ws?replay=<result id>` (optionally `&at_ms=…&speed=1|2|4|8&paused=true`): it then gets the status and its own `replay` messages but nothing of the race, and steers its replay with `{"type": "replay_control", "speed": 4, "paused": false, "at_ms": 60000}` without a login. `GET /api/results/{id}/replay?at_ms=…` gives a single moment of a replay. `probe` comes only while an administrator measures display latency and needs no answer. `heartbeat` comes every two seconds, whatever else is sent: if you hear nothing for several seconds, the connection is dead even if nobody told you, so connect anew. Ignore types you do not know; later versions may add some. The service drops a client that reads nothing, or does not answer its WebSocket pings (libraries do so by themselves), for 30 seconds. With `/ws?display=<name>` your client is named in the service's log; its commands are then refused with `too_late`, but for `chaos`, when the network held them up for seconds. Reading needs no login, and every client gets the same messages. Lanes count from 0, times are milliseconds. A client may send commands as JSON messages (`{"type": "pause"}`); `chaos` needs no login, every other command needs race control: send the token as `Authorization: Bearer` with the upgrade request. Browsers cannot set that header on a WebSocket, so a page of another site can read the stream and call chaos, but not command the race. A refused command is answered only to its sender with `{"type": "error", "code": …}`.

**Commands over HTTP.** `POST /api/commands` takes the same JSON as the WebSocket (component `Command`) and answers 204, or an error with the code the WebSocket would send (`bad_message` is `bad_request` there). The new state reaches every display over the WebSocket.

Read the run under way and the saved results, without a login (`no_run` with 404 while nothing runs):

```sh
curl http://localhost:8080/api/run
curl http://localhost:8080/api/results
curl http://localhost:8080/api/results/1/export.csv
```

Start the chosen race with a race control token, then call chaos, which needs none:

```sh
curl -X POST -H "Authorization: Bearer $SLOTPILOT_TOKEN" -H 'Content-Type: application/json' \
  -d '{"type": "start"}' http://localhost:8080/api/commands
curl -X POST -H 'Content-Type: application/json' -d '{"type": "chaos"}' http://localhost:8080/api/commands
```

Follow the race live, in JavaScript (a browser, or Node.js 22 or later, which has `WebSocket` built in):

```js
const ws = new WebSocket('ws://localhost:8080/ws');
ws.onmessage = ({ data }) => {
  const msg = JSON.parse(data);
  if (msg.type === 'snapshot') {
    const rows = msg.standings.map((s) => `lane ${s.lane + 1}: ${s.laps} laps, best ${s.best_lap_ms ?? '-'} ms`);
    console.log(msg.state, (msg.elapsed_ms / 1000).toFixed(1), 's |', rows.join(' | '));
  } else if (msg.type === 'announcements') {
    for (const event of msg.events) console.log('event:', event.kind);
  }
};
```

## License

SlotPilot is licensed under the MIT License (`MIT`). See [`LICENSE`](LICENSE) for the full text. Versions before December 16, 2026 were licensed under GPL-3.0-or-later.

The fonts shipped with the UI are licensed under the SIL Open Font License. The HEIC photo decoder in the UI is [libheif](https://github.com/strukturag/libheif) with libde265, built for the browser by [libheif-js](https://github.com/catdad-experiments/libheif-js), licensed under the GNU Lesser General Public License version 3. The icons are from [Lucide](https://lucide.dev), licensed under the ISC License (those derived from Feather under the MIT License). The handbook at `/docs` is built with [mdBook](https://github.com/rust-lang/mdBook) (MPL-2.0), which puts its theme, scripts (highlight.js, elasticlunr, mark.js, clipboard.js), icons (Font Awesome Free, CC BY 4.0) and fonts (Open Sans, Apache-2.0; Source Code Pro, SIL Open Font License) into it. The about page (`/about`, at the bottom of the menu) lists every third-party component in the UI, the service, the handbook and the tray with its licence text.
