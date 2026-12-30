# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository. It holds the rules, the commands and where things are; how the code works is in `docs/development/` (see "Where the internals are described").

## Project state

SlotPilot is an open-source race management system for slot-car tracks: one local Rust service (with a Svelte UI it serves itself) for Windows, macOS, Linux and Raspberry Pi, aiming to cover the analog feature set of an existing commercial race software. Version 0.4.0 is released (tag `v0.4.0`, 2026-12-30), after 0.3.0 (tag `v0.3.0`, 2026-12-25), 0.2.0 (tag `v0.2.0`, 2026-12-20) and 0.1.0 (tag `v0.1.0`, 2026-12-17). What it does is described in the handbook: its introduction, `docs/user/src/introduction.md`, is the short overview with pictures and links, and the details are on the topic pages it links to; the README's highlights pick from both.

Tried on a real track so far:

- the Cockpit-XP USB-Box on Linux: the connector test and an evening of races with refuelling and chaos; on Windows at the track (2026-12-16), installed with the installer and run from the tray;
- an OSRP device of the earlier, session-based OSRP (the OSC firmware on a Waveshare ESP32-S3-ETH-8DI-8RO, on Linux) over USB, Wi-Fi and Bluetooth LE: the connector test with inputs and relays, a short race, the radio settings, a firmware update with its trial and a rollback, a pass shown within 70 ms;
- the simplified OSRP on the same board (OSC 0.1.0, on Linux, 2026-12-23 and 2026-12-24): the connector test with inputs and relays over USB, track power and the chaos, start and ready buttons, races over USB and Wi-Fi, the USB cable pulled (it also powers the board) and the network gone during a race, renaming, firmware updates to a newer version and back;
- the tray on KDE and on Windows (with the Cockpit-XP USB-Box above; macOS built by hand only, CI just compiles its code on Linux).

Not tried yet: the Carrera Digital Control Unit (cable and Bluetooth LE, built against the published protocol and a fake only; the editor offers it and races follow its start lights, start key, fuel and pit lane, see `docs/development/controllers.md`; not yet its position tower); the Bepfe-Impulselektronik (built against a fake only; the editor and the connector test offer it, see `docs/development/controllers.md`); the simplified OSRP over Bluetooth LE, on other boards and in a longer race, and its return to the old firmware after a firmware update broken off; the Cockpit-XP Arduino Due on the track (not planned for now); hardware on Windows other than the Cockpit-XP USB-Box, on macOS and on the Raspberry Pi; start lights at the controller's outputs on a real track (fake controllers only); lap corrections, chaos switches and start buttons on a real track; the OSC firmware on the Arduino Due and the Raspberry Pi Pico 2. New in 0.4.0 and not tried on a real track either: the metre lap over several heats (cars going on where they stopped, a pass while rolling out, noted positions); a whole race day run from one race view; changing drivers during practice and qualifying in groups; a race series sent from club to club as a series package (tried by the maintainer with two test installations on one computer, not between two real tracks); rain at random by average times, and tire changes without tire wear; one input for several purposes and a chaos button of several lanes; reading the pins of a Cockpit-XP USB-Box or an OSRP device; the speech table with real voices on Windows and the Raspberry Pi; the pages and race views on real phones and tablets.

## Languages and private notes

- The local requirements and notes (`../private/`, outside the repo) are German. Everything checked in is in **English**: commit messages, README and other docs, and code comments. The UI is multilingual (see the constraints in `docs/development/architecture.md`).
- `../private/anforderungen.md` (in the folder above this repo, beside `firmware-osc/`) is the current requirements document and its only copy; record new or changed requirements there. Priority "hoch" means first version. It is internal and will eventually be dropped, so this file states the decisions that matter on its own. `../private/` lies outside every repo on purpose, so it is never committed and stays local.
- Never put requirement IDs in anything checked in (code, comments, docs, this file, commit messages, PRs). Describe the behaviour instead.

## OSRP submodule

`osrp/` is the OSRP specification (`README.md`) with language-neutral test vectors (`test-vectors/`, conversations in `sessions/`) that `slotpilot-cc-osrp` and the firmware test against (`docs/development/testing.md`, "OSRP: test vectors and conversations"). It is a Git submodule of its own repository, https://github.com/element54/osrp (clone with `--recurse-submodules` or run `git submodule update --init`; the CI jobs that build the crates fetch it too).

- Change the spec, the vectors and the connector together: commit and push in `osrp/` first, then commit the new submodule commit here with the connector change (scope `osrp`).
- The specification is the only source of truth: the connector is tested against it, not against a device.
- The firmware, OSC (Open Slot Central: ESP32-C3 and ESP32-S3, also the Waveshare ESP32-S3-ETH-8DI-8RO with Ethernet, Raspberry Pi Pico 2 and Pico 2 W, Arduino Due), is a repository of its own, https://github.com/element54/firmware-osc, not part of this one; its simulator `osc_sim` serves the connector's ignored test `talks_to_the_firmware_simulator` (`OSRP_SIM`).

## Layout

- `Cargo.toml` is the workspace root; the crates are in `crates/<crate-name>/`. Shared settings (version, edition 2024, license, minimum Rust 1.100, lints) live in the root `[workspace.package]` and `[workspace.lints]`.
- **Dependencies:** add one only once code uses it; nothing in Cargo warns about unused ones, so CI checks for them with cargo-machete (`cargo machete --with-metadata`; a build-dependency only `build.rs` uses goes into `[package.metadata.cargo-machete] ignored`). Declare it once in the root `[workspace.dependencies]` (internal crates as `slotpilot-core = { path = "crates/slotpilot-core" }`) and reference it from the crate with `slotpilot-core.workspace = true`. CI builds with `--locked`, so commit `Cargo.lock` with every change to a `Cargo.toml`.
- `ui/` is the Svelte + Vite + TypeScript app, managed with pnpm, tested with Vitest and formatted by Prettier (`ui/.prettierrc.json`). **Run `pnpm format` before committing UI changes**; list bulk formatting commits in `.git-blame-ignore-revs`.
- **API types come from the OpenAPI specification, never written by hand** (`docs/development/users-and-api.md`, "Types in the UI"). After changing what the HTTP API or the WebSocket takes or gives (or the version): the Rust change, `UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file` (writes `schemas/openapi.json`), then `pnpm gen:api` in `ui/` (writes `ui/src/lib/api-types.ts`, never edited), and commit all three.
  - When that changes the race data views get (`Snapshot`, `Status`, the events), `pnpm gen:plugin-types` makes the type file for plugins anew (`ui/public/slotpilot-plugin.d.ts`, never edited; a test fails until then); it goes into the same commit.
- **Limits come from the service too:** the UI takes the service's limits that the schemas and the OpenAPI specification do not state (most laps of a correction, longest run name …) from `schemas/slotpilot.limits.json` through `ui/src/lib/limits.ts`, never as numbers of its own. The file is made from the Rust constants by a test that fails when it is out of date: after changing or adding a limit, `UPDATE_LIMITS=1 cargo test -p slotpilot-server the_limits_file` (list a new one in `crates/slotpilot-server/src/limits.rs`) and commit the file with the change (`docs/development/testing.md`, "The limits file").
- **Build the UI and the handbook before a release build** of the service: release builds embed `ui/dist/` and `docs/user/book/` (`build.rs` only warns without them; `packaging/build.sh` refuses). Debug builds read them from disk.
- `examples/plugins/<id>/` are example plugins, packages to zip and upload, which tests hold to the package's rules, the type file for plugins and the interface (`docs/development/plugins.md`, "The example plugins").
- `builtin/extensions/<id>/` are the built-in themes, which `slotpilot-store` embeds in release builds (`docs/development/extensions.md`, "Built-in themes").
- **Docs:**
  - The handbook is an mdBook in `docs/user/` (`book.toml`, pages in `src/`, `SUMMARY.md` the outline), served under `/docs`. Its pictures and the README's come from `pnpm screenshots` (`docs/development/building.md`, "Screenshots").
  - The picture grids of the introduction, the race views page and the themes page are HTML with the classes of `docs/user/css/gallery.css`.
  - The README is a short showcase and the handbook's introduction a short overview: keep their claims true to the topic pages, and put details there.
  - `CONTRIBUTING.md` is the guide for contributors.
  - `CHANGELOG.md` is made from the commits by git-cliff (`cliff.toml`), never edited by hand. The section of 0.1.0 is a summary written in `cliff.toml`'s template, not a list of commits, and those of 0.2.0, 0.3.0 and 0.4.0 have a summary written there above their lists of commits; they describe those releases and stay as they are (`docs/development/releasing.md`, "The changelog").
  - `docs/API.md` is the API for other programs; the handbook's `reference/api.md` includes it (`{{#include ../../../API.md:body}}`), so its links must be absolute URLs.
- **Workflows** (`.github/workflows/`): `ci.yml` (with `checks.yml`) checks every push and pull requests from forks, `packages.yml` builds and tries the packages, `release.yml` publishes a tag `v*`, `pages.yml` puts the docs on GitHub Pages; details in `docs/development/testing.md` ("What CI runs") and `releasing.md`.
- **Pinning:** every action is pinned by its full commit SHA with the exact version as a comment (`uses: owner/action@<sha> # v1.2.3`); add a new one the same way, never by a tag or branch. Tools come in exact versions too (no `-latest` runners) and are raised by hand, every place at once: the list is in `docs/development/releasing.md`, "Raising the pinned tools".

## Commands

Rust, from the repo root:

```sh
cargo build
cargo test                                  # all crates
cargo test -p slotpilot-core                # one crate
cargo test -p slotpilot-core <test_name>    # tests whose name contains <test_name>
cargo clippy --workspace --all-targets --locked -- -D warnings   # as CI; must stay free of warnings
cargo fmt                                   # format; `cargo fmt --all --check` to verify
cargo deny check advisories licenses        # advisories and licences (deny.toml)
cargo machete --with-metadata               # dependencies no code uses (cargo-machete 0.10.1, as CI)
cargo run -p slotpilot-server
cargo run -p slotpilot-tray                 # the tray, with target/debug/slotpilot-server (build that first)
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
pnpm format                  # format with Prettier; `pnpm format:check` to verify
pnpm gen:api                 # make src/lib/api-types.ts from ../schemas/openapi.json
pnpm gen:plugin-types        # make public/slotpilot-plugin.d.ts, the type file for plugins, from the UI's code
pnpm screenshots [<filter>]  # handbook and README pictures (builds the UI and the service, by hand only)
pnpm viewshots <folder>      # pictures of every race view and certificate design outside the repo; `pnpm viewshots compare <a> <b> <diff>` compares two runs
pnpm sizecheck <folder> [B,A]  # pictures and layout checks of the pages at common screen sizes, by tier (building.md)
pnpm update-test <folder>    # the check before a release: the last release's data updated to this version (releasing.md)
pnpm series-test [--keep]    # the check before a release that touches series: a series sent round three installations (releasing.md)
pnpm rule-check              # the check before a release: requirement IDs, private paths, UI texts
pnpm soak <folder>           # the check before a release: a long simulated race with a restart, measured
```

Handbook, from the repo root (mdBook 0.5.4 and lychee 0.24.2, as in CI):

```sh
mdbook build docs/user   # into docs/user/book/, served at /docs
packaging/pages.sh build dev <out-dir>   # the online docs of dev/ (handbook and api/), as GitHub Pages gets them
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'   # links and anchors of the docs, offline (lychee.toml); after mdbook build
```

Changelog, from the repo root:

```sh
git-cliff -o CHANGELOG.md                  # regenerate the changelog from the commits (cliff.toml)
git-cliff --tag vX.Y.Z -o CHANGELOG.md     # before tagging a release: the new commits under that version
packaging/release-notes.sh <version>       # the release notes of a version (e.g. 0.2.0) from CHANGELOG.md, as the release publishes them
```

Run the app, from the repo root: `pnpm --dir ui build`, then `cargo run -p slotpilot-server` and open http://localhost:8080 (the first visit creates the first administrator; keys 1–8 on the race page simulate passes). **For experiments, point `SLOTPILOT_DATA_DIR` at a scratch folder** (e.g. `SLOTPILOT_DATA_DIR=/tmp/slotpilot-dev cargo run -p slotpilot-server -- --no-browser`), so the real profiles, users and database (`slotpilot.db`) stay untouched; the default data folder is `~/.config/slotpilot` on Linux, `%APPDATA%\SlotPilot` on Windows, `~/Library/Application Support/SlotPilot` on macOS. Other options, `SLOTPILOT_ADDR`, `pnpm dev` and resetting a password: `docs/development/getting-started.md`; logging options: `docs/development/operations.md`, "Logging".

## Where the internals are described

`docs/development/README.md` is the index. Before changing code, read the file of the area the task touches. **Every change updates, where it is affected, the matching file in `docs/development/`, the handbook (`docs/user/`) and `docs/API.md`, together with the code.**

Guides:

- `getting-started.md`: tools, clone, first build, the service with a scratch data folder, the simulator, hot reload.
- `building.md`: release builds, screenshots, viewshots, the check of the screen sizes, packages, the online docs.
- `testing.md`: test layers and helpers, timing-safe tests, the checks, what CI runs, trying hardware.
- `releasing.md`: versions, the changelog, tagging, the release workflow, failed releases, pinned tools.

Areas:

- `architecture.md`: crates, constraints, the session, commands, crash recovery, latency, serving the UI and handbook.
- `users-and-api.md`: the database, its migrations and UUIDs, users, roles, logins, the side menu's rights, the HTTP API, OpenAPI, errors, API tokens.
- `drivers-cars-teams.md`: drivers, cars, lane assignments, teams, the guests' sign-up.
- `profiles.md`: track and race profiles as files, their API and editors.
- `racing.md`: how a run goes: heats, fuel, pit stops, start lights, reaction times, penalties, corrections, the event log.
- `results.md`: saved results, run names, certificates, printouts, replays, records, statistics, series, race evenings.
- `series-package.md`: the package that takes a series to another installation: format, matching, preview, taking over, tracks of others.
- `data-import.md`: reading the data of other race programs: the neutral model, source formats, keys, safety.
- `controllers.md`: the track's devices and connectors, the LED start light, the wiring tests, the OSRP devices page.
- `ui.md`: the browser UI: pages, speech, presets, help, the extensions page and its editors, printing, UI texts.
- `views.md`: race views in the UI: the view directory, frame, view and block interfaces, layouts, blocks, plugin views.
- `extensions.md`: design values, themes, extension packages, layouts and certificate designs in store and API, previews.
- `plugins.md`: plugin parts: manifest, features, forms, settings, the plugin API and log, the type file, the examples.
- `operations.md`: backups (also automatic and before an update), the service page, logging, browser start, tray, packages, online docs.

## Confidential protocol material

`slotpilot-cc-cockpitxp` talks to the track hardware of Cockpit-XP: the "Cockpit-XP Arduino Due" and the "Cockpit-XP USB-Box". They have these names everywhere, in every UI language and in logs and docs; their values in track profiles and the API are `cockpitxp_arduino_due` and `cockpitxp_usb_box`. Up to 0.2.0 they were called "legacy"; the old values are still read, never written (`docs/development/profiles.md`).

`slotpilot-cc-bepfe` talks to the Bepfe-Impulselektronik, called so everywhere; its value in track profiles and the API is `bepfe`. The same rules hold for it.

- **The protocols of these devices are never described in the repo.** Only the implementation is there, limited to what the connectors need: no protocol notes, tables or prose, neither in docs and comments nor in tests and commit messages.
- The confidential protocol notes are in `../private/`, which is local only. Never commit them, copy or paraphrase their text, or link to files in `../private/` from tracked files.

## License

MIT (full text in `LICENSE`, held by “The SlotPilot contributors”; GPL-3.0-or-later before 2026-12-16). Use the SPDX identifier `MIT` in `Cargo.toml` and `package.json` files.

## Versioning and commits

- **Versions follow [SemVer 2.0.0](https://semver.org/)** (`MAJOR.MINOR.PATCH`). Before 1.0.0, a breaking change raises MINOR.
- **Commit messages follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)**: `<type>(<scope>)!: <description>`.
  - Types: `feat` and `fix`, plus `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style`.
  - Scope is the crate name without the `slotpilot-` prefix (`core`, `cc`, `cc-sim`, `cc-cockpitxp`, `cc-osrp`, `cc-wiring`, `cc-rpigpio`, `cc-adalight`, `cc-carrera-cu`, `cc-bepfe`, `store`, `import`, `control`, `server`, `tray`, `ui`), `packaging` for `packaging/` (all package kinds, Arch and Windows included), or `osrp` for the `osrp/` submodule. Leave it out for changes across the whole repo; the workflows in `.github/` are type `ci` without a scope.
  - Mark a breaking change with `!` and a `BREAKING CHANGE:` footer.
- Commit types map to version bumps: `feat` raises MINOR, `fix` raises PATCH, and a breaking change raises MAJOR (MINOR before 1.0.0; `[bump]` in `cliff.toml` makes `git-cliff --bumped-version` follow this).

## Test-driven development

Use [TDD](https://en.wikipedia.org/wiki/Test-driven_development) wherever possible: write a failing test first, write the least code that makes it pass, then refactor with the tests green. Each feature or fix comes with the tests that drove it.

- `slotpilot-core` has no hardware or network code, so all race logic should be built test-first.
- Hardware code is tested without hardware: connectors parse and produce byte streams that tests can feed and check, and `slotpilot-cc-sim` drives the server end to end.
- Tests of the server's HTTP API send requests and read answers through `test_support.rs` (`call`, `request` with a `Login`, `send`, `body_bytes`; refusals checked with `assert_problem`, `problem` and `code_of`), not helpers of their own.
- Skip TDD only where it does not work well, such as the visual look of the race views. Logic in the UI (state, lane filtering, presets, i18n) is still tested.
