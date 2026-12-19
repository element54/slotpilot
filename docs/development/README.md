# Development notes

These files describe how the code works, one area each, for people working on SlotPilot and for Claude. Every change to the code updates the file of its area.

The four guides under "Start here" walk through the work around the code. The files under "By area" each begin with what the area is and where its code lives.

## Start here

- [getting-started.md](getting-started.md): From a fresh machine to a running service with the simulator and the UI with hot reload.
- [building.md](building.md): Release builds with the UI and the handbook inside, the screenshots, the packages for each system and the online docs.
- [testing.md](testing.md): Tests first, the test layers and their helpers, timing-safe tests, running the tests and checks, what CI runs, trying real hardware.
- [releasing.md](releasing.md): Version numbers, raising the version, the changelog, tagging, what the release workflow does and what to do when a release fails.

## By area

- [architecture.md](architecture.md): The decided architecture and the crates, the constraints that shape the code, and how the core and the server fit together (connections, the session, commands, setup choices, crash recovery, latency, chaos), and serving the UI and the handbook.
- [users-and-api.md](users-and-api.md): Users, logins and roles, the first administrator, the HTTP API, its OpenAPI description and its errors (RFC 9457 problems), the UI's generated types, API tokens.
- [drivers-cars-teams.md](drivers-cars-teams.md): Drivers, cars, lane assignments, teams and the guests' sign-up by QR code.
- [profiles.md](profiles.md): Track and race profiles as files and their editing.
- [racing.md](racing.md): What runs and how a run goes: heats, fuel events, sector times, pit stops, tires and rain, driving style, consistency, knock-out races, brackets, pursuit races, start lights, reaction times, track power and chaos buttons, penalties, lap corrections, the event log.
- [results.md](results.md): Saved results, their certificates (the design chosen, designs built in and of one's own) and printouts (the logo for printouts), replays, records, statistics, race series and race evenings.
- [controllers.md](controllers.md): Connecting the track's devices, what a controller can do, the LED start light, the wiring test and the OSRP devices page.
- [ui.md](ui.md): The browser UI: speech, slide show, winner screen, presets, race views, race control's buttons and keys, list pages, help, icons, the about page, the extensions page with its themes, certificates and layouts tabs, the theme editor, the certificate design editor and its page, the frame geometry the editors share, the layout editor, shared pieces, printing (light on white paper, the logo at the top, the logo for printouts), forms from a description and UI texts.
- [views.md](views.md): The race views as SlotPilot knows them: the directory of the views, with the names and ids of those built in, what each entry says a view is and can do, the lookups that everything asking about a view uses, the entries of layout packages (loaded by `lib/views/packages.svelte.ts`) and links and presets waiting for them, what the frame around a view keeps and which of its screens shows when, and the interface a view is given (its mount contract, how the frame mounts a view and catches its errors, the version, one window without isolation), blocks, the small views a layout is made of (their interface, their context and their directory), the layout format in the UI, drawing a layout (as a grid or as the stack of a view built in, each block in its field), the blocks built in by group, missing blocks, and the TV big screen, the timing tower, the driver cockpit, the cockpit in columns, the sport dials and the chronograph made of blocks.
- [extensions.md](extensions.md): Design values, themes and extension packages: the named colours, fonts and images of the UI with their base values per colour scheme and area, public and internal values, the bundled fonts; the package format and manifest, the `extensions/` folder, the rules and limits a package keeps, import, export and the write lock; the themes built into the program and how to add one; the theme chosen per area and the revision in the status, the theme API, making and changing themes; layouts of race views (the variants, the grid, the blocks, limits and checks, the starter layout, in the store, making and changing them, on and off, the layout API and the revision of the views); certificate designs (the page, the fields, limits and checks, in the store, making and changing them, the API, drawing one); applying a theme in the browser (the CSS generator, no flicker, the live switch, the logo); previews of pages in a frame (the sample race, race views as previews, the interface's sample page, the messages between frame and page, previews of other extensions: the layout editor's draft and the blocks it measures).
- [operations.md](operations.md): Backup and restore, automatic backups, the service page and shutdown, logging, the browser after the start, the address for displays, the desktop tray, the packages, the online docs and the link check of the docs.
