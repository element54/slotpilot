# Development notes

These files describe how the code works, one area each, for everyone working on SlotPilot. Every change to the code updates the file of its area.

The four guides under "Start here" walk through the work around the code. The files under "By area" each begin with what the area is and where its code lives.

## Start here

- [getting-started.md](getting-started.md): From a fresh machine to a running service with the simulator and the UI with hot reload.
- [building.md](building.md): Release builds with the UI and the handbook inside, the screenshots, viewshots and the check of the screen sizes, the packages for each system and the online docs.
- [testing.md](testing.md): Tests first, the test layers and their helpers, timing-safe tests, running the tests and checks, what CI runs, trying real hardware.
- [releasing.md](releasing.md): Version numbers, raising the version, the changelog, the check before a release (with its update test, series test, rule check and soak run), tagging, what the release workflow does and what to do when a release fails.

## By area

- [architecture.md](architecture.md): The decided architecture and the crates, the constraints that shape the code, how the core and the server fit together (connections, the session, commands, setup choices, crash recovery, latency, chaos), and serving the UI and the handbook with the content security policy of its pages.
- [users-and-api.md](users-and-api.md): The database with its migrations and the UUIDs of what goes to other installations, users, logins and roles, the first administrator, what the side menu shows to whom, the HTTP API, its OpenAPI description and its errors (RFC 9457 problems), the UI's generated types, API tokens.
- [drivers-cars-teams.md](drivers-cars-teams.md): Drivers, cars, the drivers of the next run, teams and the guests' sign-up by QR code.
- [profiles.md](profiles.md): Track and race profiles as files, their API and their editors.
- [racing.md](racing.md): What runs and how a run goes: heats, fuel events, sector times, pit stops, tires and rain, driving style, consistency, knock-out races, brackets, pursuit races, start lights, reaction times, track power and chaos buttons, penalties, lap corrections, the event log.
- [results.md](results.md): Saved results and the names of runs, their certificates (the design chosen, the designs built in and of one's own) and printouts (the logo for printouts), replays, records, statistics, race series and race evenings.
- [series-package.md](series-package.md): The package that takes a race series to another installation: its format, the results in it, and what is known here of the tracks of others.
- [data-import.md](data-import.md): Reading the data of other race programs: the crate, its neutral model, what a source format is and how to add one, the keys that recognise what was imported before, how laps, heats and races are matched, and the safety of files from outside.
- [controllers.md](controllers.md): Connecting the track's devices, what a controller can do, the LED start light, the wiring test and the OSRP devices page.
- [ui.md](ui.md): The browser UI: its pages and shared pieces, speech, slide show, winner screen, presets, race control's buttons and keys, help, the about page, the extensions page with its tabs and editors (themes, certificate designs, layouts, plugins), printing and the UI texts.
- [views.md](views.md): The race views in the UI: the directory of the views and their ids, the frame and its screens, the interfaces of views and blocks, the layout format in the UI and drawing a layout, the blocks built in, the views and blocks of plugins, the version, and the eight views made of blocks.
- [extensions.md](extensions.md): Design values, themes and extension packages: the package format, folder, limits, import and export; the built-in themes; themes, layouts and certificate designs in the store and the API; applying a theme in the browser; previews in a frame.
- [plugins.md](plugins.md): Plugins, the parts of the kind `plugin` of extension packages: their views, blocks and settings, the role and features they need, forms a package describes, HTTP targets, the checksum, the plugin API and log, the type file for plugins and the example plugins.
- [operations.md](operations.md): Backup and restore (also automatic and before an update), the service page and shutdown, logging, the browser after the start, the address for displays, the desktop tray, the packages, the online docs and the link check of the docs.
