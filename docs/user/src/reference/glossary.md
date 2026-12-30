# Glossary

English terms as the handbook and the English UI use them, with the German UI term. "—" means the UI has no label of its own for the term; it is a word of the handbook.

## A

| Term | German UI term | Meaning |
|---|---|---|
| **Adalight** | — | An open protocol for LED strips on a serial port, spoken e.g. by WLED. SlotPilot uses it for the [LED start light](../operations/hardware/adalight.md). |
| **Administrator** | Administrator | The role that may do everything race control may, plus the **Admin** section: track and devices, access, appearance and output, and the system. See [Roles](../operations/users-and-tokens.md#roles). |
| **Analysis** | Analyse | A saved run as charts and figures: lap times per lap, the most consistent driver, a card per driver and the race events. See [Lap time analysis](../race-control/results-and-analysis.md#lap-time-analysis). |
| **Announcements** | Ansagen | Race events spoken on a display with sound, by the service's voices (Piper or eSpeak NG) or the display's browser, whichever comes first in the [speech output](../race-control/announcements.md#who-speaks) and can speak. See [Announcements and tones](../race-control/announcements.md). |
| **API token** | API-Token | A key with a role that other programs log in with instead of a user name and password. See [API tokens](../operations/users-and-tokens.md#api-tokens). |
| **Area** | Bereich | The part of SlotPilot a theme applies to, each with a theme of its own: the **Display** (the race views and what covers them, such as the slide show and the winner screen) or the **Interface** (every other page). See [What a theme changes](../operations/themes-and-extensions.md#what-a-theme-changes). |
| **Arming** | Scharfschalten | The first tap on the chaos button design, after which the phone may warn with a tone and vibration when it loses the connection; it calls no chaos. See [When the connection is lost](../race-control/race-views.md#when-the-connection-is-lost). |
| **Automatic backup** | Automatisch sichern | A backup the service writes by itself, by default every day at 03:00 and after each race, into the folder `backups` of the data folder. See [Automatic backups](../operations/backup-and-restore.md#automatic-backups). |
| **Automatic penalty** | Automatische Strafen | A penalty SlotPilot gives by itself, e.g. for a false start or for pressing the lane's own chaos button, if the race profile says so. See [Automatic penalties](../race-control/penalties-and-corrections.md#automatic-penalties). |

## B

| Term | German UI term | Meaning |
|---|---|---|
| **Backup** | Datensicherung | One ZIP file with everything in the data folder: database, profiles, photos, melodies, extensions and voices. See [Backup and restore](../operations/backup-and-restore.md). |
| **Bepfe-Impulselektronik** | Bepfe-Impulselektronik | A box on a serial port with a light sensor and a track power relay for each of 2 to 8 lanes. Not tried on a real one yet. See [Bepfe-Impulselektronik](../operations/hardware/bepfe.md). |
| **Best start** | Bester Start | The fastest reaction time of a start: highlighted at its lane on the race views and announced as "Best start: …". See [Reaction times](../race-control/start-lights.md#reaction-times). |
| **Between runs**, **Between groups** | Zwischen den Läufen, Zwischen den Gruppen | The state of a run between the heats of a race or the runs of a qualifying one at a time, and between the groups of a qualifying; a button such as **Start heat 2** starts the next. See [Race control's buttons](../race-control/practice-qualifying-race.md#race-controls-buttons). |
| **Block** | Baustein | A small part of a layout, such as the race clock, the standings, the lane cards, a text or an image, placed on its grid. Most blocks come with SlotPilot; a block of a plugin that is not there leaves its field empty. See [The blocks](../race-control/own-layouts.md#the-blocks). |
| **Bouncing sensor** | Prellende Sensoren | A sensor that reports passes sooner than the lane's minimum lap time. Race control is told when it happens too often. See [Sensor bounce](../race-control/practice-qualifying-race.md#sensor-bounce). |
| **Bridge switch** | — | A switch of the Bepfe-Impulselektronik that feeds the track past its relays, so that SlotPilot cannot switch the track power off. See [Known limits](../operations/hardware/bepfe.md#known-limits). |
| **Bye** | Freilos | A way into the next round without a duel, given to the best seeds when a tournament bracket's field is not a power of two. See [How the bracket works](../race-control/brackets.md#how-the-bracket-works). |

## C

| Term | German UI term | Meaning |
|---|---|---|
| **Car** | Auto | A car with a name and, if you like, maker, model, scale, class and image, put on a lane before a run. See [Cars](../race-control/drivers-cars-teams.md#cars). |
| **Certificate** | Urkunde | One A4 page per driver or team of a saved result, in one of the five designs that come with SlotPilot or a certificate design of your own, printed or saved as PDF. See [Certificates](../race-control/records-statistics-certificates.md#certificates). |
| **Certificate design** | Urkunden-Design | How a certificate looks. Five come with SlotPilot (Classic, Motorsport, Minimal, Retro, Kids); a design of your own is a part of a package: an A4 page, upright or across, with a background, fonts and fields placed on it, made in the editor on the **Certificates** tab of **Admin** → **Appearance & output** → **Extensions** or uploaded in a package on the **Installed** tab. Race control chooses the design when printing. See [Certificate designs](../operations/certificate-designs.md). |
| **Chaos** | Chaos | A pause anyone may call, e.g. after a crash on the track: the track power goes off and only race control resumes. See [Chaos](../race-control/practice-qualifying-race.md#chaos). |
| **Chaos button** | Chaos-Taster | An input at the track that calls chaos, for one lane, for several or for none. Also the race view design that turns a phone into one big chaos button. See the track profile's [Buttons](../race-control/track-profiles.md#chaos-buttons-and-switches) tab and [The chaos button](../race-control/race-views.md#the-chaos-button). |
| **Chaos switch** | Chaos-Schalter | A chaos input of the kind **Switch**: the race stays paused while it is on and goes on once every switch is off again. See [Chaos](../race-control/practice-qualifying-race.md#chaos). |
| **Clock matching** | Uhr abgeglichen | SlotPilot matches every other device's clock to the main device's, so times from several devices fit together. See [Clock matching](../operations/hardware/several-devices.md#clock-matching). |
| **Cockpit-XP Arduino Due** | Cockpit-XP Arduino Due | A Cockpit-XP controller on an Arduino Due with its original firmware, over USB serial: 32 inputs and 15 outputs, or 47 inputs. See [Cockpit-XP controllers](../operations/hardware/cockpit-xp.md#variants). |
| **Cockpit-XP controller** | — | One of the two existing controllers SlotPilot works with as they are, without flashing them: the Cockpit-XP Arduino Due and the Cockpit-XP USB-Box. See [Cockpit-XP controllers](../operations/hardware/cockpit-xp.md). |
| **Cockpit-XP USB-Box** | Cockpit-XP USB-Box | A Cockpit-XP controller over USB with 8 inputs and 8 outputs, 12 inputs and 4 relays, 16 inputs or 16 outputs. See [Cockpit-XP controllers](../operations/hardware/cockpit-xp.md#variants). |
| **Colour scheme** | Farbschema | Light or dark. Each screen chooses its own: the switch in the side menu, a race view's link (`mode=light`, `mode=dark`) or the system's setting. Not the same as a theme, which has colours for both colour schemes. See [Display settings](../race-control/race-views.md#display-settings). |
| **Command bar** | — | The bar below the header of the **Race** page with the state of the run, the race clock and race control's buttons. See [Race control's buttons](../race-control/practice-qualifying-race.md#race-controls-buttons). |
| **Connector** | Connector | The part of SlotPilot that talks to one kind of device. You choose one on **Test connector**. See [Test connector](../operations/hardware.md#test-connector). |
| **Connector log** | Connector-Log (tray menu) | A recording of everything said with the track's devices, started with `--controller-log` or the tray's **Connector log**. See [Connector log](../operations/logs.md#connector-log). |
| **Consistency race** | Gleichmäßigkeitsrennen | A race in which the most even laps win: drivers are placed by the smallest spread of their lap times. See [Consistency races](../race-control/race-formats.md#consistency-races). |
| **Consistency rating** | Gleichmäßigkeit | How evenly a driver lapped in a run: the standard deviation of the lap times without disturbed laps and outliers, rated from 5 laps. See [Consistency rating](../race-control/results-and-analysis.md#consistency-rating). |
| **Controller** | Zentrale | The device at the track that reports the passes and switches the relays, e.g. a Cockpit-XP controller or an OSRP device. See [Hardware](../operations/hardware.md). |

## D

| Term | German UI term | Meaning |
|---|---|---|
| **Data folder** | Datenordner | The one folder that holds everything SlotPilot keeps: database, profiles, photos, voices and automatic backups. See [Where the data is](../operations/installation.md#where-the-data-is). |
| **Data import** | Datenimport | Takes over the results, laps, drivers, cars, tracks and more of another race program, with a preview, a backup before it and a way to undo it. See [Data import](../operations/data-import.md). |
| **Design** | Design | The look and layout of a race view, e.g. **TV big screen**, **Timing tower** or **Driver cockpit**. See [The designs](../race-control/race-views.md#the-designs). |
| **Design value** | — | A named colour, font or image the pages are drawn with, such as the page background, the accent or the font of the numbers. A theme sets design values; those it leaves out keep the standard's. See [Colours](theme-format.md#colours). |
| **Device** | Gerät | A piece of hardware the track is wired to, listed in the track profile: 1 to 16 per track profile. See [Supported devices](../operations/hardware.md#supported-devices). |
| **Diagnostics package** | Diagnosepaket | One ZIP file with the version, the profiles in use and the logs, to attach to a bug report; names and addresses in it are replaced by placeholders. Administrators download it on the **Service** page. See [Diagnostics package](../operations/logs.md#diagnostics-package). |
| **Display** | Anzeige | A screen that shows a race view with its own lanes, colour scheme, theme, language and sound. Set one up under **Public** → **Set up a display**. See [Setting up a display](../race-control/race-views.md#setting-up-a-display). As an area of the themes, the race views on every screen together; see **Area**. |
| **Display address** | Adresse für Anzeigen und Handys | The address that links and QR codes carry, so phones and displays reach the service; automatic or fixed. See [The address for displays](../operations/network.md#the-address-for-displays). |
| **Disqualification** | Disqualifikation | A penalty after which the driver's passes no longer count; the driver is placed last and marked **DSQ**. See [Kinds of penalty](../race-control/penalties-and-corrections.md#kinds-of-penalty). |
| **Drag tree** | Drag-Baum | A type of start light, and the light of the two drag start modes: one tree for all lanes with three ambers from the top, green and red. Its red shows a false start. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Drag tree Pro** | Drag-Baum Pro | The start mode in which the drag tree lights all three ambers at once after a short random wait, and green 0.4 s later. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Drag tree Sportsman** | Drag-Baum Sportsman | The start mode in which the drag tree lights its ambers one after the other, 0.5 s each, after a short random wait, and green 0.5 s after the third. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Driver** | Fahrer | A person who drives, with a first name, a short name and, if you like, a last name, spoken name, birth date, photo and winner melody. See [Drivers](../race-control/drivers-cars-teams.md#drivers). |
| **Driver change** | Fahrerwechsel | A team's car going to the next driver, by race control or on the plan of the race profile. See [Driver changes in a run](../race-control/drivers-cars-teams.md#driver-changes-in-a-run). |
| **Driving style** | Fahrweise | With it on, fast laps use more fuel and tires and slow ones less. See [Consumption by driving style](../race-control/fuel-and-pit-stops.md#consumption-by-driving-style). |
| **Dropped results** | Streichresultate | How many of each competitor's worst results in a race series do not count. See [The table](../race-control/series-and-race-days.md#the-table). |
| **Duel** | Duell | Two drivers in a tournament bracket, driving two runs with the lanes swapped; the laps of both add up. See [Tournament brackets](../race-control/brackets.md). |

## E

| Term | German UI term | Meaning |
|---|---|---|
| **Event log** | Ereignisprotokoll | Everything that happened in a run, with the race clock: passes, commands, start lights, chaos, penalties, race events. Public like the result. See [Event log of a run](../race-control/results-and-analysis.md#event-log-of-a-run). |
| **Everyone on every lane** | Jeder auf jeder Spur | A format for more drivers than lanes: every driver drives once on every lane, and the result adds up all heats. See [Formats](../race-control/heats.md#formats). |
| **Extensions** | Erweiterungen | The page **Admin** → **Appearance & output** → **Extensions** and what it manages: packages of themes, layouts, certificate designs and plugins. See **Package** and [Themes and extensions](../operations/themes-and-extensions.md). |

## F

| Term | German UI term | Meaning |
|---|---|---|
| **False start** | Fehlstart | A pass at start/finish while the start lights count down, also while they are still dark before a drag tree's ambers or a Le Mans start; in a pursuit race also before the lane's own green. The race profile calls the start off or only announces it. See [False starts](../race-control/start-lights.md#false-starts). |
| **Five-light start** | Fünf-Lampen-Start | The default start mode: five red lights come on one per second and go out after a random wait, which is the start. Its light type is **Five-light start lights** (Fünf-Lampen-Ampel). See [Start modes](../race-control/start-lights.md#start-modes). |
| **Final** | Finale | The last heat of the format **Heats and final**, or the last duel of a tournament bracket, which decides the places of those in it. See [Formats](../race-control/heats.md#formats). |
| **Finish screen** | — | What every race view shows after each heat but the last: the heat's result, who drives next and the standings so far. See [The finish screen of a heat](../race-control/heats.md#the-finish-screen-of-a-heat). |
| **Firmware update** | Firmware aktualisieren | A new firmware put on an OSRP device over USB from the **OSRP devices** page. The device runs it on trial and goes back to the old one if it does not start. See [Firmware update](../operations/hardware/osrp-devices-page.md#firmware-update). |
| **Free driving** | Freies Fahren | Laps driven while no run is under way, kept in the lap log without a driver. Not a practice, which is a run of its own. See [Free driving](../race-control/lap-log.md#free-driving). |
| **Fuel** | Tanken | Each lap uses a share of a full tank; cars refuel standing at their refuel point. In races and practice, not in qualifying. See [Fuel](../race-control/fuel-and-pit-stops.md#fuel). |
| **Fun fact** | Funfact | Something curious worked out from your results and laps, another one in each round of the slide show. See [Fun facts](../race-control/slide-show.md#fun-facts). |

## G

| Term | German UI term | Meaning |
|---|---|---|
| **Ghost lap** | Geisterauto | In practice and qualifying, a bar per driver that fills in the time of a reference lap to drive against, switched on per display. See [Ghost lap](../race-control/race-views.md#ghost-lap). |
| **Grid** | Startaufstellung | Where the cars stand at the start: past the line (the first pass completes lap 1) or before it. Set in the track profile. See [General](../race-control/track-profiles.md#general). |
| **Guest** | Gast | A driver entered in setup by typing the name, or signed up by QR code. Counts everywhere like any driver; race control can make them a regular driver or delete them. See [Guests](../race-control/drivers-cars-teams.md#guests). |
| **Guest sign-up** | Anmeldung | Guests sign themselves up with their phones by QR code while race control has the sign-up open; race control accepts, merges or rejects each. See [Guest sign-up by QR code](../race-control/guest-sign-up.md). |

## H

| Term | German UI term | Meaning |
|---|---|---|
| **Handicap start** | Ausgleich – Langsamster zuerst | The order of a pursuit start in which the slowest driver of the qualifying starts first, so that everyone arrives at about the same time. See [Pursuit start](../race-control/race-formats.md#pursuit-start). |
| **Heat** | Lauf | One race of a race in heats, with some of the drivers on the lanes. Each heat is saved as a result of its own. See [Races in heats](../race-control/heats.md). |
| **Heat plan** | Laufplan | The heats SlotPilot plans from the drivers and the start order, each with its drivers on their lanes. See [The heat plan](../race-control/heats.md#the-heat-plan). |
| **Heats and final** | Vorläufe und Finale | A format for more drivers than lanes: groups drive heats, and the best drive a final that decides their places. See [Formats](../race-control/heats.md#formats). |

## I

| Term | German UI term | Meaning |
|---|---|---|
| **Ideal lap** | Idealrunde | The sum of a driver's best sector times, once every sector was timed. See [Sector times and top speeds](../race-control/results-and-analysis.md#sector-times-and-top-speeds). |
| **Interface** | Oberfläche | The area of every page but the race views: race control, the admin pages, the results and the guests' sign-up. See **Area**. |
| **Interrupted race** | Unterbrochenes Rennen | A run cut off by a crash or stop of the service. Race control continues it, paused, or discards it. See [After a crash](../race-control/practice-qualifying-race.md#after-a-crash). |

## K

| Term | German UI term | Meaning |
|---|---|---|
| **Knock-out race** | K.-o.-Rennen | A race in which the driver with the fewest laps goes out at the end of each section until one is left. See [Knock-out races](../race-control/race-formats.md#knock-out-races). |

## L

| Term | German UI term | Meaning |
|---|---|---|
| **Lane** | Spur | One lane of the track, with its own name, colour, minimum lap time and wiring; 1 to 16 per track. See [Lanes](../race-control/track-profiles.md#lanes). |
| **Lap correction** | Rundenkorrektur | A fix by race control for laps the sensor counted wrong: split a lap, strike a lap, change a lap time, or add or take off laps. See [Lap corrections](../race-control/penalties-and-corrections.md#lap-corrections). |
| **Lap length** | Bahnlänge | How long a lap on a lane is, in centimetres. The race views work out the speed of the last and best lap from it. See [Lanes](../race-control/track-profiles.md#lanes). |
| **Lap log** | Rundenprotokoll | The page with every lap driven on the track, also of discarded runs and from free driving, and the passes that did not count. See [Lap log](../race-control/lap-log.md). |
| **Lap race** | Rundenrennen | A race whose goal is a number of laps. See [Races](../race-control/practice-qualifying-race.md#races). |
| **Laps deducted** | Rundenabzug | A penalty that takes laps off; in a qualifying it strikes the driver's best laps. See [Kinds of penalty](../race-control/penalties-and-corrections.md#kinds-of-penalty). |
| **Layout** | Layout | A race view of your own, made of blocks on a grid, with a variant across and, if you like, upright and for phones. A part of a package, made in the editor on the **Layouts** tab of **Admin** → **Appearance & output** → **Extensions**; on the displays under **Own layouts**. See [Own race views](../race-control/own-layouts.md). |
| **Le Mans start** | Le-Mans-Start | A start mode for races only: the drivers stand away from their controllers and run to them at the green, which comes after a random wait of 3 to 8 s with the track power off. See [Start modes](../race-control/start-lights.md#start-modes). |
| **LED start light** | LED-Startampel | An LED strip or matrix that shows the start lights at the track, a device of its own spoken to over Adalight. See [Adalight start lights](../operations/hardware/adalight.md). |
| **Light type** | Typ (of a start light) | What kind of light a start light of the track profile is: five-light start lights, a traffic light or a drag tree. A light shows the start modes of its type and stays dark in the others. See [Start lights](../race-control/track-profiles.md#start-lights). |
| **Logo for printouts** | Logo für Ausdrucke | One image for the whole installation, set under **Admin** → **Appearance & output** → **Results & printing**, at the top of printed results, race days, series and the guests' sign-up notice, and on certificates unless their design brings a logo of its own. Without it the track logo is printed, else the light logo of the display's theme, else the SlotPilot logo. See [Logo for printouts](../race-control/results-and-analysis.md#logo-for-printouts). |

## M

| Term | German UI term | Meaning |
|---|---|---|
| **Main device** | Hauptgerät | The one device of a track profile whose clock is the race clock. When it fails, the run pauses. See [Main device and On failure](../operations/hardware/several-devices.md#main-device-and-on-failure). |
| **Menu** | Menü | The side menu of race control and the race views, with the pages each role may open, in sections: **Public** (**Race**, **Set up a display** and the groups **Evaluation**/Auswertung and **Competitions**/Wettbewerbe), **Displays**, **Race control** and **Admin** (the groups **Track & devices**/Bahn & Geräte, **Access**/Zugang, **Appearance & output**/Darstellung & Ausgabe and **System**). A section or group opens and closes with its title; the browser keeps which are open. Below the sections: **Handbook** and **About SlotPilot**; at the foot logging in, the language and the colour scheme. See [Finding your way](../introduction.md#finding-your-way) and [Roles](../operations/users-and-tokens.md#roles). |
| **Marks per lap** | Teilstriche je Runde | How many marks a lap has along the track, for the metre lap; set in the track profile. See [General](../race-control/track-profiles.md#general). |
| **Matching** | Abgleich | A step when a series package is imported: saying which drivers, cars and teams of the package are ones you have already. See [Who is who](../race-control/series-at-several-tracks.md#who-is-who). |
| **Metre lap** | Meterrunde | How far a car got on its last lap when a time race ended with the power off, in marks along the track; race control enters it, in a race in heats after a driver's last heat, and on the same laps more marks win. "123,47" means 123 laps and 47 marks. See [The metre lap](../race-control/practice-qualifying-race.md#the-metre-lap). |
| **Minimum lap time** | Mindestrundenzeit | Passes of a lane sooner than this after the last one are thrown away as a bouncing sensor; 1.5 s by default. See [Lanes](../race-control/track-profiles.md#lanes). |
| **Mini race** | Mini-Rennen | A quick race without a race profile, set up in a few fields on the **Race** page. It never counts for a series or a race day. See [Mini races](../race-control/practice-qualifying-race.md#mini-races). |

## N

| Term | German UI term | Meaning |
|---|---|---|
| **Name of the race** | Name des Rennens | A name race control gives a run on the **Race** page, or later on its result, e.g. "Club race December". All results of the run share it, and it stands before the kind of run wherever they show. See [Naming a run](../race-control/practice-qualifying-race.md#naming-a-run). |

## O

| Term | German UI term | Meaning |
|---|---|---|
| **On failure** | Bei Ausfall | What the loss of a device does during a run: **Pause the run** or **Only warn**. See [Main device and On failure](../operations/hardware/several-devices.md#main-device-and-on-failure). |
| **OSC** | — | Open Slot Central, an open firmware for OSRP devices on ESP32, Raspberry Pi Pico 2 and Arduino Due boards. See [Firmware OSC](../reference/firmware-osc.md). |
| **OSRP** | — | The Open Slot Racing Protocol, an open protocol between race software and the controller at the track. See [OSRP devices](../operations/hardware/osrp.md). |
| **OSRP device** | OSRP-Gerät | A controller that speaks OSRP, connected over USB, the network or Bluetooth LE and managed on the **OSRP devices** page. See [OSRP devices](../operations/hardware/osrp.md) and [The OSRP devices page](../operations/hardware/osrp-devices-page.md). |
| **Overall standings** | Gesamtwertung | The standings over all heats of a race in heats, which decide its result. See [Overall standings](../race-control/heats.md#overall-standings). |

## P

| Term | German UI term | Meaning |
|---|---|---|
| **Package** | Paket | A folder in the data folder's `extensions`, or a ZIP file of it, with an `extension.json`. It holds parts in any mix: themes, layouts, certificate designs and plugins. Its **Source** is **Made here** (its parts can be edited), **Uploaded** or **Built in**. Uploaded, exported and deleted on the **Installed** tab of **Admin** → **Appearance & output** → **Extensions**. See [The Installed tab](../operations/themes-and-extensions.md#the-installed-tab). |
| **Part** | Teil | A theme, layout, certificate design or plugin inside a package, known by the id `<package>/<part>`, e.g. `club/club-tv`. See [Packages made here](../operations/themes-and-extensions.md#packages-made-here). |
| **Penalty** | Strafe | A time penalty, laps deducted, a stop and go or a disqualification, given and taken back by race control during and after a run. See [Penalties and corrections](../race-control/penalties-and-corrections.md). |
| **Penalty catalog** | Strafenkatalog | The penalties of a race profile, offered to race control as buttons. See [Penalty settings](../race-control/penalties-and-corrections.md#penalty-settings). |
| **Phone view** | Handy | The race view design **Phone**: a driver's own lanes on a phone, with a **Chaos** button. See [The phone view](../race-control/race-views.md#the-phone-view). |
| **Piper** | Piper | The offline voices the service speaks announcements with, installed on the **Piper voices** tab. Without one for its language, the next entry of the speech output speaks. See [Installing voices](../race-control/announcements.md#installing-voices). |
| **Pit stop** | Boxenstopp | A stop at the refuel point that lasts long enough, 1 s by default. A race profile can limit pit stops or require them. See [Pit stops](../race-control/fuel-and-pit-stops.md#pit-stops). |
| **Placeholder** | Platzhalter | A name in braces, such as `{name}` or `{lap}`, that SlotPilot fills in: in the texts of a certificate design and in the `text` block of a layout. See [Placeholders](placeholders.md). |
| **Plan** | Ablauf | What a race day drives: 1 to 40 sections in order, each with a kind and a race profile. A series and a race day take a copy of a stored one. See [Plans](../race-control/series-and-race-days.md#plans). |
| **Planned changes** | Geplante Wechsel | The race profile's plan by which the service hands each team car to the next driver every so many minutes, warned and counted down. See [Driver changes in a run](../race-control/drivers-cars-teams.md#driver-changes-in-a-run). |
| **Plugin** | Plugin | A part of a package, written by someone outside SlotPilot: race views and blocks for layouts of its own, in JavaScript that runs in the browser of the displays, with settings of its own. It shows things only; an administrator approves the plugins of a package once, then switches each on and off on the **Plugins** tab of **Admin** → **Appearance & output** → **Extensions**. See [Plugins](../operations/plugins.md) and [Writing plugins](writing-plugins.md). |
| **Points scheme** | Punkteschema | How a race series gives points: by place, plus bonuses for the fastest lap, the pole and taking part. See [The points scheme](../race-control/series-and-race-days.md#the-points-scheme). |
| **Pole position** | Pole-Position | The first place of a qualifying. See [Qualifying](../race-control/practice-qualifying-race.md#qualifying). |
| **Practice** | Training | A run without a goal to reach, ranked by the best lap or the most laps, with or without a time limit. See [Practice](../race-control/practice-qualifying-race.md#practice). |
| **Preset** | Preset | A display's settings saved in the service under a name, opened by a short link or QR code; listed under **Presets**, and in the menu under **Displays** when marked **Show in menu**. See [Presets](../race-control/race-views.md#presets). |
| **Pursuit start** | Verfolgungsstart | A lap race in which every lane gets its green at a time of its own, from the best laps of the qualifying before it, fastest first or, as a handicap start, slowest first; whoever completes the laps first wins. See [Pursuit start](../race-control/race-formats.md#pursuit-start). |

## Q

| Term | German UI term | Meaning |
|---|---|---|
| **Qualifying** | Qualifying | A run that decides the pole position and can set the start order, with everyone at once, in groups or one at a time on one lane. See [Qualifying](../race-control/practice-qualifying-race.md#qualifying). |

## R

| Term | German UI term | Meaning |
|---|---|---|
| **Race** | Rennen | A lap race or a time race under a race profile. **Race** is also the page where race control sets up and runs every run. See [Races](../race-control/practice-qualifying-race.md#races) and [The race page](../race-control/practice-qualifying-race.md#the-race-page). |
| **Race clock** | Rennuhr | The clock of a run, kept by the main device. The event log lists everything by it. See [Event log of a run](../race-control/results-and-analysis.md#event-log-of-a-run). |
| **Race control** | Rennleitung | The people who run races, and their role: set up and run races, penalties, drivers and cars, race profiles, series and more. See [Roles](../operations/users-and-tokens.md#roles). |
| **Race control log** | Protokoll der Rennleitung | A log of race control's commands in every run, with time, user and details, for race control and administrators. See [Race control log](../operations/logs.md#race-control-log). |
| **Race day** | Renntag | A date with its track, its drivers and its plan, of a series ("Day 1") or on its own; SlotPilot sets up its sections in turn. See [Driving a race day](../race-control/series-and-race-days.md#driving-a-race-day). |
| **Race event** | Rennereignis | Something worth telling during a run, e.g. a fastest lap, a lead change or the final lap: shown as a text notice and announced. See [Announcements and tones](../race-control/announcements.md). |
| **Race in heats** | Rennen in Läufen | A race with more drivers than lanes, driven as several heats whose overall standings decide the result. See [Races in heats](../race-control/heats.md). |
| **Race profile** | Rennprofil | The rules runs are driven under: kind of race, length, fuel, tires, rain, start lights, penalties, heats and driver changes. See [Race profiles](../race-control/race-profiles.md). |
| **Race series** | Serie | A season of race days whose races count by a points scheme into one table. See [Series and race days](../race-control/series-and-race-days.md). |
| **Race view** | Rennansicht | A page that shows the race for the audience or the drivers: a design, a layout or a plugin's view, opened by link, QR code or preset without a login. See [Race views and presets](../race-control/race-views.md). |
| **Rain** | Regen | Off unless the race profile switches it on: rain comes at random or when race control calls it, announced 30 s before by default. See [Rain](../race-control/fuel-and-pit-stops.md#rain). |
| **Ready button** | Bereit-Taster | An input at a driver's stand with which the lane's driver says they are ready to start a race or the next heat; pressed again, not ready any more. It never starts anything; a race profile can have the start buttons wait until everyone is ready. See [Ready buttons](../race-control/track-profiles.md#ready-buttons) and [Ready to start](../race-control/practice-qualifying-race.md#ready-to-start). |
| **Reaction time** | Reaktion | The time from a driver's green to the car's first pass at start/finish or a timing point, taken after every start through a start mode. Shown on the race views, in the result and in the statistics. See [Reaction times](../race-control/start-lights.md#reaction-times). |
| **Record** | Rekord | The track record and the best lap of each driver, car and lane on a track, worked out from the saved results. See [Records](../race-control/records-statistics-certificates.md#records). |
| **Refuel point** | Tankpunkt | Where a lane's cars refuel and change tires, pit stops count and a stop and go is served: over the start/finish sensor, over a refuel sensor of its own, in a refuel zone, or none. See [Where cars refuel](../race-control/fuel-and-pit-stops.md#where-cars-refuel) and, for its sensors, [Refuel point](../race-control/track-profiles.md#refuel-point). |
| **Refuel zone** | Tankzone | A refuel point between an entry and an exit sensor, where the car stands to refuel. See [Refuel point](../race-control/track-profiles.md#refuel-point). |
| **Regular drivers** | Stammfahrer | Who drives in a series: every race day begins with this list. See [Making a series](../race-control/series-and-race-days.md#making-a-series). |
| **Release connection** | Verbindung lösen | A button in the form of a driver, car or team that takes back a matching with one of another club, so that the next series package asks again. See [If somebody was matched wrongly](../race-control/series-at-several-tracks.md#if-somebody-was-matched-wrongly). |
| **Replay** | Replay | A saved run played again in the race views as it was driven. See [Replays](../race-control/results-and-analysis.md#replays). |
| **Result** | Ergebnis | What SlotPilot saves of every run that ends with a result: all lap times, penalties, corrections and the event log. Public to everyone. See [Saved results](../race-control/results-and-analysis.md#saved-results). |
| **Role** | Rolle | What a user may do: **Race control** or **Administrator**. Spectators, drivers and guests need no account. See [Roles](../operations/users-and-tokens.md#roles). |
| **Run** | Lauf | One practice session, qualifying, race or mini race, from the start until it is over. See [Practice, qualifying and race](../race-control/practice-qualifying-race.md). |

## S

| Term | German UI term | Meaning |
|---|---|---|
| **Saved team** | — | A team kept on the **Teams** page, with statistics of its own; it can race in a team series and in a race in heats. See [Saved teams](../race-control/drivers-cars-teams.md#saved-teams). |
| **Section** | Abschnitt | A part of a race day (a practice, qualifying or race under a race profile), or in a knock-out race the laps or minutes at whose end a driver goes out. See [Plans](../race-control/series-and-race-days.md#plans) and [Knock-out races](../race-control/race-formats.md#knock-out-races). |
| **Sector** | Sektor | A part of a lap between two timing points, or between a timing point and start/finish. See [Sector times and top speeds](../race-control/results-and-analysis.md#sector-times-and-top-speeds). |
| **Series package** | Serienpaket | One ZIP file with a race series and all that goes with it, passed from club to club so that each can drive race days of it on its own track. See [A series at several tracks](../race-control/series-at-several-tracks.md). |
| **Service** | Dienst | The program `slotpilot-server`, which counts the laps, talks to the devices and serves every page. Administrators watch, restart and stop it on the **Service** page. See [Service and tray](../operations/service-and-tray.md). |
| **Set up a display** | Anzeige einrichten | The page **Public** → **Set up a display**, where you choose a design, layout or plugin view with its lanes and settings, and get its link, QR code or preset. See [Setting up a display](../race-control/race-views.md#setting-up-a-display). |
| **Setup** | Einrichtung | The state of the **Race** page while nothing runs, where race control chooses what runs, the profiles and the drivers; the command bar says **Ready to start**. **Set up next**, or during a race day the button for the next step, goes back to it. See [Setting up a run](../race-control/practice-qualifying-race.md#setting-up-a-run). |
| **Short name** | Kürzel | Exactly 3 characters for a driver or team, shown where there is little room. See [Drivers](../race-control/drivers-cars-teams.md#drivers). |
| **Show logo** | Logo zeigen | A display setting. Off, the race view shows no track, theme or SlotPilot logo; a layout's own image stays. See [Display settings](../race-control/race-views.md#display-settings). |
| **Signal tone** | Töne | A short tone that a display with sound plays for many race events, made by its browser and chosen per display. It needs no voice and stays when speech is off. See [Signal tones](../race-control/announcements.md#signal-tones). |
| **Simulator** | Simulator (ohne Hardware) | A device without hardware that comes with SlotPilot: keys on the **Race** page stand in for the track's sensors, on up to 8 lanes. See [Drive the simulator](../getting-started/first-race.md#drive-the-simulator). |
| **Slide show** | Diashow | Records, the latest races, series tables, highlights, fun facts, a quiz question, your own images and the sign-up's QR codes, shown by the race views after a minute in setup. See [Slide show](../race-control/slide-show.md). |
| **Speech output** | Sprachausgabe | The administrators' settings for the announcements: a table of who speaks them, in order and with which voice, and which events are spoken. See [Speech output settings](../race-control/announcements.md#speech-output-settings). |
| **Speed trap** | Speedtrap | Two sensors at a known distance on one device that measure a lane's top speed. See [Timing points and speed trap](../race-control/track-profiles.md#timing-points-and-speed-trap). |
| **Spoken name** | Rufname | What announcements call a driver or team instead of the first name or name, e.g. a nickname. See [Drivers](../race-control/drivers-cars-teams.md#drivers). |
| **Spread** | Streuung | The standard deviation of a driver's lap times, by which a consistency race places the drivers. See [Consistency races](../race-control/race-formats.md#consistency-races). |
| **Standard** | Standard | SlotPilot's own look, the theme every area shows until another is chosen; it cannot be changed or deleted. See [Themes that come with SlotPilot](../operations/themes-and-extensions.md#themes-that-come-with-slotpilot). |
| **Start button** | Start-Taster | An input at the track that, held long enough, starts the run set up or the next heat, or resumes a pause, without a login. See [Start buttons](../race-control/track-profiles.md#start-buttons) and [Starting by a button at the track](../race-control/practice-qualifying-race.md#starting-by-a-button-at-the-track). |
| **Start by race control** | Start durch die Rennleitung | The start mode without a countdown: green at once when race control clicks **Start**, so there is no false start. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Start gap** | Startabstand | In a pursuit race, how long after the first green a driver started, pauses not counted; shown in the result. See [Racing it](../race-control/race-formats.md#racing-it). |
| **Start lights** | Startampel | The countdown before a start, in the start mode of the race profile, e.g. five reds that go out at the start; yellow during a pause. On every screen, and on lamps at the track if wired. See [Start lights and false starts](../race-control/start-lights.md). |
| **Start mode** | Startart | How the start lights count down, chosen in the race profile for each occasion (race, qualifying, resuming): **Five-light start**, **Traffic light**, **Drag tree Sportsman**, **Drag tree Pro**, **Start by race control**, **Le Mans start** or none. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Start order** | Startreihenfolge | The order of the drivers of a race in heats or a tournament bracket: drawn, by hand or by qualifying. See [Choosing the drivers and the start order](../race-control/heats.md#choosing-the-drivers-and-the-start-order). |
| **Start/finish sensor** | Start/Ziel-Sensor | The input that counts a lane's laps. See [Wiring](../race-control/track-profiles.md#wiring). |
| **Statistics** | Statistik | Races, wins, podiums, laps and best laps of drivers, cars and saved teams, worked out from the saved results. See [Statistics](../race-control/records-statistics-certificates.md#statistics). |
| **Stint** | Einsatz | In a practice whose drivers take turns, the time from when a driver gets a lane until somebody else does, or until they get another car. The result lists their laps by stint. See [Taking turns in practice](../race-control/practice-qualifying-race.md#taking-turns-in-practice). |
| **Stop and go** | Stop and Go | A penalty: the driver must stand at the penalty point for a set time within a few laps, else it turns into a time penalty. See [Stop and go](../race-control/penalties-and-corrections.md#stop-and-go). |
| **System service** | — | The service run by systemd on Linux, without a desktop and without the tray. See [As a system service, without a desktop](../operations/installation/linux.md#as-a-system-service-without-a-desktop). |

## T

| Term | German UI term | Meaning |
|---|---|---|
| **Team** | Team | Several drivers who take turns with one car on one lane; every lap counts for the driver who drove it. See [Teams](../race-control/drivers-cars-teams.md#teams). |
| **Test connector** | Connector testen | The administrators' page that connects one device by hand and logs every change at its pins. See [Test connector](../operations/hardware.md#test-connector). |
| **Test track profile** | Bahnprofil testen | The administrators' page that shows the wiring of the chosen track profile live, device by device and lane by lane. See [Test track profile](../operations/hardware.md#test-track-profile). |
| **Theme** | Theme | A look for an area: colours for the light and the dark colour scheme, fonts, a logo and, on the race views, a background image. **Standard** and three themes come with SlotPilot (Neon, Scanner, Masters of the Circuit); others come in packages you make, upload or copy in. A race view's link or a preset may choose a theme of its own. See [Themes and extensions](../operations/themes-and-extensions.md). |
| **Time penalty** | Zeitstrafe | A penalty that adds seconds to the driver's total time. See [Kinds of penalty](../race-control/penalties-and-corrections.md#kinds-of-penalty). |
| **Time race** | Zeitrennen | A race over a time: it finishes the lap under way or ends with the metre lap when the time has run out. See [Races](../race-control/practice-qualifying-race.md#races). |
| **Timing point** | Messpunkt | A sensor along a lane that splits the lap into sectors, up to 8 per lane. See [Timing points and speed trap](../race-control/track-profiles.md#timing-points-and-speed-trap). |
| **Tires** | Reifen | Off unless the race profile switches tire wear on: tires wear lap by lap and are changed at the refuel point, as **Slicks** or **Rain tires**. See [Tires](../race-control/fuel-and-pit-stops.md#tires). |
| **Top speed** | Top-Speed | The fastest speed on a lane, from a speed trap or a sector of known length. See [Sector times and top speeds](../race-control/results-and-analysis.md#sector-times-and-top-speeds). |
| **Tournament** | — | A race day whose plan leads to one deciding race, e.g. practice, qualifying and a race with a tournament bracket. See [Tournaments](../race-control/series-and-race-days.md#tournaments). |
| **Tournament bracket** | Turnierbaum | A format for more drivers than lanes: duels in single elimination up to the final, with a race for third place. See [Tournament brackets](../race-control/brackets.md). |
| **Track logo** | Bahnlogo | A track profile's logo, shown on certificates and printouts when there is no logo for printouts, and as the one logo of the race views (their header, the winner screen, the finish screen of a heat) in place of the theme's logo and the SlotPilot logo. See [Track logo](../race-control/track-profiles.md#track-logo). |
| **Track power** | Fahrstrom | The power on the lanes, which SlotPilot switches with relays: off during a pause and once the run is over. See [Track power](../race-control/practice-qualifying-race.md#track-power). |
| **Track power relay** | Fahrstrom-Relais | The output that switches a lane's power. See [Wiring](../race-control/track-profiles.md#wiring). |
| **Track profile** | Bahnprofil | Everything about the track: lanes, devices, wiring, refuel points, timing points, start lights and logo. See [Track profiles](../race-control/track-profiles.md). |
| **Track record** | Streckenrekord | The fastest lap ever driven on a track profile, worked out from the saved results and announced when beaten. See [Records](../race-control/records-statistics-certificates.md#records). |
| **Traffic light** | Verkehrsampel | A start mode and a type of start light: red, then red and yellow for two steps, one second each with a beep, then green; no random wait. See [Start modes](../race-control/start-lights.md#start-modes). |
| **Tray** | — | The program `slotpilot-tray`, SlotPilot's icon in the desktop's notification area, which starts the service and ends it again. See [In the desktop's tray](../operations/service-and-tray.md#in-the-desktops-tray). |

## U

| Term | German UI term | Meaning |
|---|---|---|
| **uid** | uid | The fixed id of an OSRP device, by which a track profile knows it. See [Connections](../operations/hardware/osrp.md#connections). |

## V

| Term | German UI term | Meaning |
|---|---|---|
| **Variant** | Variante | One of the up to three forms of a layout, each with a grid and blocks of its own: **Across** (required), **Upright** and **Phone**. A display shows the one that fits its screen. See [What a layout is](../race-control/own-layouts.md#what-a-layout-is). |

## W

| Term | German UI term | Meaning |
|---|---|---|
| **Winner melody** | Siegermelodie | A sound file of a driver or saved team that the race views play instead of the fanfare when they win. See [Winner melodies](../race-control/drivers-cars-teams.md#winner-melodies). |
| **Winner screen** | Siegerbildschirm | The final classification every race view shows once a race, mini race, qualifying or race in heats is over, until race control clicks **Set up next**. See [The winner screen](../race-control/race-views.md#the-winner-screen). |
| **Wiring** | Verdrahtung | Which pin of which device each sensor, relay, button and lamp of the track is on, set in the track profile. See [Wiring](../race-control/track-profiles.md#wiring). |
