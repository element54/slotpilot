# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project state

SlotPilot is an open-source race management system for slot-car tracks. It aims to cover the analog feature set of an existing commercial race software and to run on Windows, macOS, Linux and Raspberry Pi. Implemented so far: lap counting, lap and time races, standings and race control in `slotpilot-core`; the connector interface and the simulator; track and race profiles as JSON files in `slotpilot-store`; a service that runs a race on the chosen profiles and streams it over WebSocket; a first race view in the browser with profile selection; local users with roles and login (first administrator created in the browser, password reset from the command line, a plain users page); drivers and cars with photos, managed in the UI and assigned to lanes before the start; and practice, qualifying (all at once or one at a time on one lane) and races, chosen in the setup and configured in the race profile, with race events (fastest lap, lead change, final lap, …) sent to the browsers and shown as short text notices; editing track and race profiles in the browser, with JSON Schemas for the files in `schemas/`; race views for displays (TV big screen and timing tower) and for phones opened by link without login (the phone view asks for its lanes if the link has none and remembers them; anyone may call chaos from it, which pauses the race, while pause and resume need race control); races with more drivers than lanes (lane rotation, or heats and a final, set in the race profile's `meeting` section; drivers and start order chosen in setup); and the legacy connector crate with a `monitor` example, not yet wired into the service or track profiles. spoken announcements in the race views (offline: Piper, else eSpeak NG) with every event switchable per display; and view presets stored in the service, opened by link or QR code; fuel for races (set in the race profile's `fuel` section, the same for every car: consumption per lap, refuelling while a car stands over the start/finish sensor, laps on an empty tank uncounted or penalised); saved results of every finished run (practice, qualifying, race, each heat and the overall result of a race in heats) with all lap times, on a results page for everyone with a print view and JSON and CSV export; runs survive a crash of the service (a journal in the database; after a restart race control continues the run, paused, or discards it); start lights as in Formula 1, shown in race control and the race views with tones (set in the race profile's `start_lights` section: before races and heats, qualifying runs and resuming; a false start aborts the countdown or is only announced; yellow during a pause). Setup choices (profiles, what runs, chosen drivers, start order and draw, last qualifying result) are kept in the database and survive a restart of the service. Still missing: the other race view designs, wiring the legacy connector into the service, and start lights on the controller's outputs (the lights are software only so far).

**Languages:** the local `docs/` (requirements and drafts) are German. Everything checked in is in **English**: commit messages, README and other docs, and code comments. The UI is multilingual (see constraints below).

- `docs/anforderungen.md` is the current requirements document and its only copy; record new or changed requirements there. Priority "hoch" means first version. It is internal and will eventually be dropped, so this file states the decisions that matter on its own. `docs/` and `private/` are git-ignored on purpose; they stay local.
- Never put requirement IDs in anything checked in (code, comments, docs, this file, commit messages, PRs). Describe the behaviour instead.
- `docs/entwuerfe/` holds the visual drafts for the 8 race views (TV big screen, timing tower, driver cockpit, analysis, phone, three analog-gauge styles). The top-level `*.html` files are rendered, static and offline, with fonts embedded. `quelle/*.dc.html` are the original templates with `{{…}}` placeholders and `<sc-for>` loops; they show which data each view binds. `screenshots/` has a PNG of each view at its native size.

## Layout and commands

- `Cargo.toml` is the workspace root; the crates are in `crates/<crate-name>/`. Shared settings (version, edition 2024, license, minimum Rust 1.100, lints) live in the root `[workspace.package]` and `[workspace.lints]`. Add a dependency only once code uses it, because Cargo warns about unused ones: declare it once in the root `[workspace.dependencies]` (internal crates as `slotpilot-core = { path = "crates/slotpilot-core" }`) and reference it from the crate with `slotpilot-core.workspace = true`.
- `ui/` is the Svelte + Vite + TypeScript app, managed with pnpm and tested with Vitest. `pnpm build` writes static files to `ui/dist/`, which the service will serve.

Rust, from the repo root:

```sh
cargo build
cargo test                                  # all crates
cargo test -p slotpilot-core                # one crate
cargo test -p slotpilot-core <test_name>    # tests whose name contains <test_name>
cargo clippy --all-targets                  # must stay free of warnings
cargo fmt                                   # format; `cargo fmt --check` to verify
cargo run -p slotpilot-server
```

UI, from `ui/`:

```sh
pnpm install
pnpm dev                     # dev server with hot reload
pnpm test                    # Vitest, single run
pnpm test <file-filter>      # only test files whose path matches
pnpm vitest run -t "<name>"  # only tests whose name matches
pnpm check                   # svelte-check and tsc
pnpm build                   # static build to ui/dist/
```

Run the app (from the repo root): `pnpm --dir ui build`, then `cargo run -p slotpilot-server` and open http://localhost:8080. On the first visit the browser asks for the first administrator; race control, profile selection and simulated passes need a login (administrator or race control), watching does not. Logged in, keys 1–8 simulate passes (holding a key keeps the car on the sensor, e.g. to refuel); Shift with a digit presses that lane's chaos button and Shift+0 one without a lane; race control's shortcuts are Enter (start, next run or heat), space (pause and resume), Escape (pause, as chaos) and `?` (list of shortcuts), in `ui/src/lib/shortcuts.ts`. Ending, discarding and restarting deliberately have none. `SLOTPILOT_ADDR` (default `0.0.0.0:8080`) and `SLOTPILOT_UI_DIR` (default `ui/dist`) override the address and the UI folder. `SLOTPILOT_DATA_DIR` overrides the profile folder (default: `~/.config/slotpilot` on Linux, `%APPDATA%\SlotPilot` on Windows, `~/Library/Application Support/SlotPilot` on macOS); the data folder also holds the database `slotpilot.db` (users, sessions, settings). For experiments, point it at a scratch folder so the real profiles and users stay untouched. For UI work, keep the server running and use `pnpm dev`, which forwards `/ws` and `/api` to `127.0.0.1:8080`.

Forgotten password, on the service machine (works with or without the service running; does not start it): `cargo run -p slotpilot-server -- reset-password <username>`, or `slotpilot-server reset-password <username>` with a built binary. It prints a new random password and ends all of that user's sessions.

## How the pieces talk

- `slotpilot-core` has no serde and no I/O. The server maps core types to its own DTOs in `crates/slotpilot-server/src/protocol.rs`; that file defines the WebSocket JSON protocol, and `ui/src/lib/protocol.ts` mirrors it. Change both together.
- A connector hands the server a `Connection`: a blocking `Receiver<TrackEvent>` (read on its own thread) and a `Controller` whose `now()` is the controller clock. Every race control command is stamped with `controller.now()`, never the host clock.
- `session.rs` holds the race and is tested without a network; `app.rs` parses browser messages and broadcasts a full snapshot to every browser after each change, and 10 times a second while a race is live. Browsers never get deltas.
- Users and logins: `slotpilot-store` keeps the SQLite database (`db.rs`: `Database`, migrations by `PRAGMA user_version`, only ever append; tables per module, e.g. `users.rs`, `settings.rs`). The server's `auth.rs` hashes passwords (Argon2id), makes session tokens (stored as SHA-256 hashes) and checks roles; `api.rs` is the JSON HTTP API under `/api/` (`me`, `setup`, `login`, `logout`, `me/password`, `users`, and `settings` for administrators: how long a new login lasts, 1 hour to 30 days, set on the users page), mirrored by `ui/src/lib/api.ts`. The login is the `slotpilot_session` cookie (`HttpOnly; SameSite=Strict`). Every browser gets the WebSocket snapshots; a message that changes something is accepted only if the cookie sent with the WebSocket upgrade is a valid session with a sufficient role, checked again for each message (`app.rs` gets the caller's role; refused messages get the error `unauthorized`). After login or logout the UI opens a new WebSocket. What each role may do is in `required_role` in `app.rs` and the `Auth` methods, and `ui/src/lib/permissions.ts` mirrors it for showing and hiding controls. The race control app's pages sit in a collapsible side menu (`ui/src/lib/menu.ts`) in three sections, in this order: public, race control, admin; each role sees only the pages it may open.
- Drivers, cars and lane assignments are in the same database (`drivers.rs`, `cars.rs`, `lanes.rs`); driver photos are files in `<data dir>/photos/` (`photos.rs`). The server's `roster.rs` shares the database with `auth.rs` (one `Arc<Mutex<Database>>`) and builds each lane's driver and car for the snapshot; `roster_api.rs` is the HTTP API under `/api/drivers` and `/api/cars` for race control and admins, while `GET /api/drivers/{id}/photo` is public because race views show photos without a login. Photo addresses carry `?v=<mtime>` so browsers reload a new photo. Lanes are assigned over the WebSocket (`assign_lane`, only in setup); any change to drivers or cars calls `App::refresh_lanes`, which publishes a new snapshot.
- What runs (practice, qualifying or race) is chosen in setup with `select_kind`; `session.rs` keeps it as a `Heat`. After each change the server sends the snapshot and then, if any, an `announcements` message with the race events; `ui/src/lib/announcements.ts` turns them into text.
- Profiles are files in `<data dir>/tracks/` and `<data dir>/races/`, one per profile; the file name without `.json` is the id. Each starts with `"format"` (`slotpilot.track` / `slotpilot.race`) and `"version"` (1), is checked before the rest, and unknown fields are rejected to catch typos. Times are in seconds (`min_lap_s`, `duration_s`), since people edit these files by hand for now. A track profile also says which controller the service connects to (`controller`: missing or `simulator`, or `legacy` with a `port`) and how each lane is wired (`sensor`, `power`, `chaos_button`: input or output number and active level), plus `chaos_buttons` that belong to no lane (e.g. a marshal's); the legacy controller needs a sensor on every lane, and no input or output may be used twice (checked by the parser only, not the schema). The service does not yet connect to the controller the profile names; it always runs the simulator. Missing `tracks/` or `races/` folders get default profiles on start. Invalid files are logged and skipped. Profiles can only change (select, reload) in setup, never during a race.
- Profile editing: `profile_api.rs` serves `/api/tracks` and `/api/races` (race profiles: race control and admins; track profiles: admins only) and writes through `ProfileDir` (validated by the normal parser, written atomically). Edits apply at once in setup, otherwise on the next return to setup. `schemas/*.schema.json` are hand-written; `crates/slotpilot-store/tests/schema.rs` keeps them in step with the parser, so change both together.
- Races in heats: `session.rs` runs a `Meeting` as `Heat::Meeting`; between heats the state is `between_runs`, and while a heat runs `track.lanes` and `standings` show that heat, so race views need no special case. The snapshot's `meeting` carries the plan and overall standings. A heat's race ending is announced as `heat_over`, the end of the whole race as `meeting_over` with the overall winner, never as `race_over`.
- Speech: `speech.rs` synthesizes with Piper (`SLOTPILOT_PIPER` or PATH; voices as `<data dir>/voices/<lang>/*.onnx` with `.onnx.json`) or else eSpeak NG (`SLOTPILOT_ESPEAK` or PATH), one at a time, cached in `<data dir>/speech-cache/`. `speech_api.rs` serves `GET /api/speech` and `/api/speech/voices` without login; `qr.rs` serves `GET /api/qr` (SVG). The views speak via `ui/src/lib/speech.ts`; which events a display speaks is in `ui/src/lib/views/say.ts`, which must list every announcement kind (checked at compile time).
- Results: the session gives each run a random id and, at each publish, hands over `ResultChange`s (`take_result_changes`): `Save` once per finished run or heat, `Forget` when race control discards a run (or restarts one not yet over). `app.rs` writes them through `slotpilot-store/src/results.rs` (`RaceResult`, the `slotpilot.result` format with `schemas/slotpilot.result.v1.schema.json`; JSON and CSV export). The server's `results.rs` builds results from the core types; `result_api.rs` serves `/api/results` (list, detail, `export.json`, `export.csv` for everyone; delete for race control and admins).
- Setup choices: `Session::setup_choices` and `restore_choices` (`SetupChoices`, drivers and cars by id); `app.rs` writes them as JSON to the `setup_choices` setting whenever they change and restores them on start, before a journaled run is offered for recovery.
- Crash recovery: while a run is under way the session journals it (`journal.rs`: a `Begin` entry with the profiles as JSON, lanes, entrants and start order; then every accepted command and every pass and leave with its race-clock time, and run ids). `app.rs` writes the entries through `slotpilot-store/src/journal.rs` and the race clock at most once a second; leaving the run clears the journal. On start, `App::new` reads it and `Session::offer_recovery` replays it on a scratch session; a run not over is offered in the snapshot's `recovery`, and `recover_run` replays it for real (no announcements, no results saved again), pauses it at the last known time and shifts the new controller clock onto the old race clock (`ClockShift`), since the controller clock may start again from zero. The race logic must stay deterministic for the replay: anything random (start order draw, run ids) is journaled.
- View presets: `presets.rs` in the store (settings kept as opaque JSON), `preset_api.rs` under `/api/presets` (race control and admins; `GET /api/presets/{slug}` is public). `/?preset=<slug>` opens one.
- Start lights: `slotpilot-core/src/start_lights.rs` is the timing (five reds one per second, a random hold of 0.2–3 s, lights out = start, then 3 s green). `session.rs` holds a `Start` or `Resume` that waits for them as a `Countdown` (checked before it begins, so it cannot fail later), lets them go out in `advance` from `tick` and from track events, and then applies the command stamped with the time they went out. Nothing is journaled during the countdown; the command is journaled at that time, so a replay needs no lights. While it runs, the session is not in setup; any other command calls it off (a pause, so also chaos). A pass during it is a false start (`false_start` announcement). The snapshot's `start_lights` (red count, green, yellow for a pause) drives `ui/src/StartLightsPanel.svelte`; displays beep from `ui/src/lib/startLights.ts` and `tones.ts` (Web Audio, offline), switched with the `start_lights` entry in `say.ts`. `App::is_live` includes the countdown so it ticks 10 times a second.
- Track power and chaos buttons: the snapshot's `track_power` says whether the lanes get power (on in setup and between runs, so cars can drive to the grid, and while a run runs; off during the start lights countdown, a pause, after the end and while a recovery is offered). `App::publish` switches it through `Controller::set_power` whenever it changes; connectors without relays ignore it. A chaos button is the track event `TrackEvent::Chaos { lane }` (`lane` is `None` for a button that belongs to no lane): while something runs or counts down, the session pauses it as race control would (journaled as that pause) and announces `chaos_called` with the lane, if any. The simulator presses one with `sim_chaos` (Shift with the lane's digit in race control, Shift+0 for one without a lane).
- Chaos: the `chaos` WebSocket message is the only one that needs no login (`required_role` returns `None`; `call_chaos` in `permissions.ts`); it pauses what runs, and only race control resumes.
- Race views: `ui/src/main.ts` picks race control (no `view` parameter), a view (`/?view=tv|tower|phone&lanes=1,3&theme=dark|light&lang=de|en`, lanes 1-based, all lanes if left out; the phone view instead asks and keeps the choice in `localStorage`) or the chooser (`/?view`). Views live in `ui/src/views/`, their logic in `ui/src/lib/views/`; they are read-only, need no login and use the locally shipped fonts in `ui/public/fonts/` (OFL).
- UI texts live in `ui/src/lib/i18n/de.ts` and `en.ts` (the English catalogue must have every German key; TypeScript checks it). Theme colours are CSS variables in `ui/src/app.css`; components use only those.

## Naming rule and confidential material

- **Nothing checked in may name or point to the commercial software or the controller that the legacy connector talks to.** This covers identifiers, crate and feature names, file names, comments, strings, UI labels, tests, docs and commit messages. Call it "legacy" (`slotpilot-cc-legacy`, "Legacy-Zentrale" in the UI). Describe the hardware generically, e.g. "Arduino Due, 32 inputs / 15 outputs", not by its vendor variant names.
- `docs/` and `private/` are local only and do use those names. When carrying text from them into a tracked file, remove the names. Never link to files in `private/` from tracked files.
- `private/` holds the confidential protocol notes. Never commit it or paste its prose. `slotpilot-cc-legacy` implements the protocol in code, limited to what the connector needs.

## License

GPL-3.0-or-later (full text in `LICENSE`). Use the SPDX identifier `GPL-3.0-or-later` in `Cargo.toml` and `package.json` files.

## Versioning and commits

- **Versions follow [SemVer 2.0.0](https://semver.org/)** (`MAJOR.MINOR.PATCH`). Before 1.0.0, a breaking change raises MINOR.
- **Commit messages follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)**: `<type>(<scope>)!: <description>`.
  - Types: `feat` and `fix`, plus `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style`.
  - Scope is the crate name without the `slotpilot-` prefix (`core`, `cc`, `cc-sim`, `cc-legacy`, `store`, `server`, `ui`). Leave it out for changes across the whole repo.
  - Mark a breaking change with `!` and a `BREAKING CHANGE:` footer.
- Commit types map to version bumps: `feat` raises MINOR, `fix` raises PATCH, and a breaking change raises MAJOR.

## Test-driven development

Use [TDD](https://en.wikipedia.org/wiki/Test-driven_development) wherever possible: write a failing test first, write the least code that makes it pass, then refactor with the tests green. Each feature or fix comes with the tests that drove it.

- `slotpilot-core` has no hardware or network code, so all race logic should be built test-first.
- Hardware code is tested without hardware: connectors parse and produce byte streams that tests can feed and check, and `slotpilot-cc-sim` drives the server end to end.
- Skip TDD only where it does not work well, such as the visual look of the race views. Logic in the UI (state, lane filtering, presets, i18n) is still tested.

## Decided architecture

The service is written in Rust. The browser UI is TypeScript with Svelte and Vite, built as static files that the Rust service serves itself, and gets live data over WebSocket. Java is explicitly not wanted. The service is a single local binary on the machine wired to the track controller; any number of browsers on the LAN connect to it. There is no cloud.

Planned Rust workspace crates:

| Crate | Role | Depends on |
| --- | --- | --- |
| `slotpilot-core` | Race logic: modes, laps, times, fuel, qualifying, scoring. No hardware or network code | – |
| `slotpilot-cc` | Circuit Connector: common trait for all track controllers (read events, switch outputs) | core |
| `slotpilot-cc-sim` | Simulator connector: passes triggered by keyboard or at random | cc |
| `slotpilot-cc-legacy` | Connector for the existing legacy controller (Arduino Due) over USB/serial | cc |
| `slotpilot-store` | Track and race profiles as JSON files; SQLite for drivers, cars, users, races, laps, view presets; JSON (versioned, with JSON Schema) and CSV export | core |
| `slotpilot-server` | axum/tokio web server, auth and roles, WebSocket live data, offline generation of announcements, view presets, race orchestration | core, cc, cc-sim, cc-legacy, store |
| `slotpilot-ui` | TypeScript browser UI | server (HTTP/WS) |

All crates live in this repo. The simulator must keep the whole system usable without any track hardware.

## Constraints that shape the code

- **Timing comes from the controller**. Lap times use the hardware timestamps (1 ms resolution), never host or browser clocks. Debounce each lane with a minimum lap time.
- **Fully offline**. The service serves the UI and fonts itself; no CDNs and no Google Fonts. The `quelle/` templates load Google Fonts, but the implementation must not. Speech output uses local TTS (Piper or eSpeak NG) or pre-rendered clips, never the browser's online voices.
- **Audio plays only in the browser, per display**. There is no audio output on the service machine; the central display (e.g. TV) has its own speaker. The server synthesizes announcements (offline TTS) and serves them as audio files; each display plays only the events for its selected lanes plus general race events. Browsers block audio until a user gesture, so each display needs an explicit "sound on" step. Several voices per language are planned, but the first version ships one voice per language: keep the voice a parameter (in TTS calls, the audio cache key and presets) rather than hard-coding it.
- **Race views are lane selection + design**. A view is configured by choosing lanes first, then one of the designs in `docs/entwuerfe/`. Designs must therefore render any subset of 1–8 lanes. The combination (lanes, design, theme, language, sound setting) can be saved as a server-side preset, opened by link or QR code, e.g. a "TV" preset with all lanes.
- **Multilingual UI**. German and English from the start, more languages addable without code changes. No hard-coded UI strings; all text goes through translation files. The language is chosen per browser/display, and announcements are synthesized in the display's language.
- **Light and dark mode**. Every race view design must work in both themes; use theme variables, not hard-coded colors. The drafts in `docs/entwuerfe/` are dark only. Theme and language are part of a view preset.
- **Track profile vs race profile.** Settings are split in two saved profiles. A track profile holds everything about the track: lanes, minimum lap time per lane, grid position, hardware. A race profile holds everything that defines a race but not the track: lap or time race, laps or duration, finish rule, fuel, later penalties, qualifying. Several race profiles exist side by side (e.g. short and long lap race); a race is created from one track profile and one race profile. Profiles are stored as JSON files, one per profile, versioned and with a JSON Schema, so they can be shared; everything else is in SQLite. In `slotpilot-core` they map to `TrackSettings` and `RaceRules`.
- **Race control** can start, pause, resume, abort and restart a race; chaos is a pause that stops all lanes. The race profile sets whether the running lap continues through a pause or restarts, and whether a time race's clock runs or stops. Aborting comes in two kinds: *discard* (false start, change settings; no result) and *end with result* (`Race::end`; drivers not at the finish are classified with their laps). Restart throws the run away and goes back to setup with the same choices; the race begins again only when race control presses Start (announced as a restart). A run that was already over keeps its result.
- **No lost races**. Race state is persisted continuously and can be resumed after a crash or disconnect.
- **Latency**: the display updates within 200 ms of a pass.
- **Hardware-dependent features** (refuelling, chaos button, relays, start lights) are driven by the track profile and hidden when the hardware is absent. The lane count can be set from 1 to 8.
- **Auth**: local users only, Argon2 password hashes. Roles are Administrator, Rennleitung (race control) and Zuschauer/Fahrer (spectator/driver, no login). The display and phone views must work without logging in. An admin password can be reset from the CLI.
- **First target hardware**: the existing legacy controller (Arduino Due with shield) over USB, still running its original firmware so the existing software stays usable. The first track has 2 lanes, one sensor per lane that serves as both start/finish and refuel point, 2 power relays and 2 chaos buttons, and no start lights.
