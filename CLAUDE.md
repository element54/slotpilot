# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository. It holds the rules, the commands and where things are; how the code works is in `docs/development/` (see "Where the internals are described").

## Project state

SlotPilot is an open-source race management system for slot-car tracks: one local Rust service (with a Svelte UI it serves itself) for Windows, macOS, Linux and Raspberry Pi, aiming to cover the analog feature set of an existing commercial race software. What it does is described in the handbook: its introduction, `docs/user/src/introduction.md`, is the short overview with pictures and links, and the details are on the topic pages it links to; the README's highlights pick from both.

Tested on the real track so far: the Legacy USB-Box on Linux (connector test and an evening of races with refuelling and chaos), and an OSRP device of the earlier, session-based OSRP (the OSC firmware on a Waveshare ESP32-S3-ETH-8DI-8RO, on Linux) over USB, Wi-Fi and Bluetooth LE (connector test with inputs and relays, a short race, the radio settings, a firmware update with its trial and a rollback, a pass shown within 70 ms); the tray on KDE only (Windows just built and tested by CI; macOS untested: built by hand only, CI just compiles its code on Linux). Still missing: the simplified OSRP on a real device, a longer race on it, the Legacy Arduino Due on the track (not planned for now), hardware on Windows, macOS and the Raspberry Pi, start lights at the controller's outputs on a real track (fake controllers only), lap corrections and chaos switches on a real track, an OSRP device's USB cable unplugged during a race, and the OSC firmware on the Arduino Due and the Raspberry Pi Pico 2.

## Languages and private notes

- The local requirements and notes (`../private/`, outside the repo) are German. Everything checked in is in **English**: commit messages, README and other docs, and code comments. The UI is multilingual (see the constraints in `docs/development/architecture.md`).
- `../private/anforderungen.md` (in the folder above this repo, beside `firmware-osc/`) is the current requirements document and its only copy; record new or changed requirements there. Priority "hoch" means first version. It is internal and will eventually be dropped, so this file states the decisions that matter on its own. `../private/` lies outside every repo on purpose, so it is never committed and stays local.
- Never put requirement IDs in anything checked in (code, comments, docs, this file, commit messages, PRs). Describe the behaviour instead.

## OSRP submodule

`osrp/` is the OSRP specification (`README.md`) with language-neutral test vectors (`test-vectors/`, conversations in `sessions/`) that `slotpilot-cc-osrp` and the firmware test against (see `docs/development/testing.md`, "OSRP: test vectors and conversations"). It is a Git submodule of its own repository, https://github.com/element54/osrp (clone with `--recurse-submodules` or run `git submodule update --init`; the CI jobs that build the crates fetch it too).

- Change the spec, the vectors and the connector together: commit and push in `osrp/` first, then commit the new submodule commit here with the connector change (scope `osrp`).
- The specification is the only source of truth: the connector is tested against it, not against a device.
- The firmware, OSC (Open Slot Central: ESP32-C3 and ESP32-S3, also the Waveshare ESP32-S3-ETH-8DI-8RO with Ethernet, Raspberry Pi Pico 2 and Pico 2 W, Arduino Due), is a repository of its own, https://github.com/element54/firmware-osc, not part of this one; its simulator `osc_sim` serves the connector's ignored test `talks_to_the_firmware_simulator` (`OSRP_SIM`).

## Layout

- `Cargo.toml` is the workspace root; the crates are in `crates/<crate-name>/`. Shared settings (version, edition 2024, license, minimum Rust 1.100, lints) live in the root `[workspace.package]` and `[workspace.lints]`.
- **Dependencies:** add one only once code uses it, because Cargo warns about unused ones. Declare it once in the root `[workspace.dependencies]` (internal crates as `slotpilot-core = { path = "crates/slotpilot-core" }`) and reference it from the crate with `slotpilot-core.workspace = true`. CI builds with `--locked`, so commit `Cargo.lock` with every change to a `Cargo.toml`.
- `ui/` is the Svelte + Vite + TypeScript app, managed with pnpm, tested with Vitest and formatted by Prettier (`ui/.prettierrc.json`). **Run `pnpm format` before committing UI changes**; list bulk formatting commits in `.git-blame-ignore-revs`.
- **API types come from the OpenAPI specification, never written by hand** (`docs/development/users-and-api.md`, "Types in the UI"). After changing what the HTTP API or the WebSocket takes or gives (or the version): the Rust change, `UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file` (writes `schemas/openapi.json`), then `pnpm gen:api` in `ui/` (writes `ui/src/lib/api-types.ts`, never edited), and commit all three. When that changes the race data views get (`Snapshot`, `Status`, the events), `pnpm gen:plugin-types` makes the type file for plugins anew (`ui/public/slotpilot-plugin.d.ts`, never edited; a test fails until then), which goes into the same commit.
- **Build the UI and the handbook before a release build** of the service: release builds embed `ui/dist/` and `docs/user/book/` (`build.rs` only warns without them; `packaging/build.sh` refuses). Debug builds read them from disk.
- `examples/plugins/<id>/` are example plugins, packages to zip and upload, which tests hold to the package's rules, the type file for plugins and the interface (`docs/development/plugins.md`, "The example plugins").
- `builtin/extensions/<id>/` are the built-in themes, which `slotpilot-store` embeds in release builds (`docs/development/extensions.md`, "Built-in themes").
- Docs: the handbook is an mdBook in `docs/user/` (`book.toml`, pages in `src/`, `SUMMARY.md` the outline), served under `/docs`. The README is a short showcase; keep its claims true to the handbook. The introduction stays short: a detail belongs on its topic page, not there. The picture grids of the introduction, the race views page and the themes page are HTML with the classes of `docs/user/css/gallery.css`. `CONTRIBUTING.md` is the guide for contributors; `CHANGELOG.md` is made from the commits by git-cliff (`cliff.toml`), never edited by hand. The first release's section is not a list of commits but a summary written in the template of `cliff.toml` (the branch for a version without a previous version); keep it true to the handbook (`docs/development/releasing.md`, "The changelog"). `docs/API.md` is the API for other programs, which the handbook's `reference/api.md` takes in with `{{#include ../../../API.md:body}}` (between the `ANCHOR` comments), so its links must be absolute URLs that work on GitHub and in the book. Pictures for the handbook and the README come from `pnpm screenshots` (`docs/development/building.md`, "Screenshots").
- `.github/workflows/`: `ci.yml` checks every push and pull request on Linux and Windows (`docs/development/testing.md`, "What CI runs"), with its per-system steps in the reusable `checks.yml`, and compiles and lints the code for macOS on Linux (no macOS runners: GitHub often cancelled them); `packages.yml` builds and tries every package for Linux and Windows (macOS has none: people build the app themselves, `packaging/macos/build.sh`, the handbook's macOS page); `release.yml` runs on tags `v*` equal to the workspace version, calls `ci.yml` and `packages.yml`, and publishes only when both pass; `pages.yml` puts the docs on GitHub Pages (`docs/development/releasing.md`, and `operations.md`, "Online docs").
- **Pinning:** every action in the workflows is pinned by its full commit SHA with the exact version as a comment (`uses: owner/action@<sha> # v1.2.3`); add a new one the same way, never by a tag or branch. `.github/dependabot.yml` raises them once a month in one grouped pull request (`ci:` commits). Tools come in exact versions too (pnpm in `ui/package.json`'s `packageManager`, Node and the release Rust in the workflows' `env`, mdBook, lychee and cargo-deny in the workflows, container images by digest, runner images by version, never `-latest`) and are raised by hand, every place at once: the list is in `docs/development/releasing.md`, "Raising the pinned tools".

## Commands

Rust, from the repo root:

```sh
cargo build
cargo test                                  # all crates
cargo test -p slotpilot-core                # one crate
cargo test -p slotpilot-core <test_name>    # tests whose name contains <test_name>
cargo clippy --all-targets -- -D warnings   # must stay free of warnings
cargo fmt                                   # format; `cargo fmt --check` to verify
cargo deny check advisories licenses        # advisories and licences (deny.toml)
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
```

Handbook, from the repo root:

```sh
mdbook build docs/user   # into docs/user/book/, served at /docs
packaging/pages.sh build dev <out-dir>   # the online docs of dev/ (handbook and api/), as GitHub Pages gets them
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'   # links and anchors of the docs, offline (lychee.toml); after mdbook build
```

Locally this uses the installed `mdbook` (0.5.4, the version CI installs; `packaging/check-mdbook.sh` says whether it is the one the packages need) and `lychee` (0.24.2, as in CI).

Changelog, from the repo root:

```sh
git-cliff -o CHANGELOG.md                  # regenerate the changelog from the commits (cliff.toml)
git-cliff --tag vX.Y.Z -o CHANGELOG.md     # before tagging a release: the new commits under that version
packaging/release-notes.sh <version>       # the release notes of a version (e.g. 0.2.0) from CHANGELOG.md, as the release publishes them
```

Run the app, from the repo root: `pnpm --dir ui build`, then `cargo run -p slotpilot-server` and open http://localhost:8080 (the first visit creates the first administrator; keys 1–8 on the race page simulate passes, see `docs/development/getting-started.md`). **For experiments, point `SLOTPILOT_DATA_DIR` at a scratch folder** (e.g. `SLOTPILOT_DATA_DIR=/tmp/slotpilot-dev cargo run -p slotpilot-server -- --no-browser`), so the real profiles, users and database (`slotpilot.db`) stay untouched; the default data folder is `~/.config/slotpilot` on Linux, `%APPDATA%\SlotPilot` on Windows, `~/Library/Application Support/SlotPilot` on macOS. `SLOTPILOT_ADDR` (default `0.0.0.0:8080`) overrides the address, `SLOTPILOT_UI_DIR` and `SLOTPILOT_DOCS_DIR` serve the UI and the handbook from a folder. For UI work, keep the server running and use `pnpm dev`, which forwards `/ws`, `/api` and `/docs` to `127.0.0.1:8080`. Logging options (`-v`…`-vvv`, `RUST_LOG`, `--log-dir`, `--controller-log`) are in `docs/development/operations.md`, "Logging"; a forgotten password is reset with `cargo run -p slotpilot-server -- reset-password <username>`.

## Where the internals are described

How the code works is described per area in `docs/development/` (for people and for Claude; `README.md` there is the index). Four guides walk people through the work around the code:

- `docs/development/getting-started.md`: the tools, the clone, the first build, the service with a scratch data folder, the simulator and the UI with hot reload.
- `docs/development/building.md`: release builds, the screenshots, the packages and the online docs.
- `docs/development/testing.md`: the test layers and their helpers, timing-safe tests, running tests and checks, what CI runs, trying hardware by hand.
- `docs/development/releasing.md`: versions, raising the version, the changelog, tagging and the release workflow, what to do when a release fails, raising the pinned tools.

The areas:

- `docs/development/architecture.md`: the decided architecture and the crates, the constraints that shape the code, and how the core and the server fit together (connections, the session, commands, setup choices, crash recovery, latency, chaos, serving the UI and the handbook, the content security policy of the pages).
- `docs/development/users-and-api.md`: users, logins and roles, the first administrator, the HTTP API, its OpenAPI description and its errors (RFC 9457 problems), the UI's generated types, API tokens.
- `docs/development/drivers-cars-teams.md`: drivers, cars, lane assignments, teams and the guests' sign-up by QR code.
- `docs/development/profiles.md`: track and race profiles as files and their editing.
- `docs/development/racing.md`: what runs and how a run goes: heats, fuel events, sector times, pit stops, tires and rain, driving style, consistency, knock-out races, brackets, pursuit races, start lights, reaction times, track power and chaos buttons, penalties, lap corrections, the event log.
- `docs/development/results.md`: saved results, their certificates (the design chosen, designs built in and of one's own) and printouts (the logo for printouts), replays, records, statistics, race series and race evenings.
- `docs/development/controllers.md`: connecting the track's devices, what a controller can do, the LED start light, the wiring test and the OSRP devices page.
- `docs/development/ui.md`: the browser UI: speech, slide show, winner screen, presets, race views, race control's buttons and keys, list pages, help, icons, the about page, the extensions page with its Installed, themes, certificates, layouts and plugins tabs (the question before the plugins of a package are approved), the theme editor, the certificate design editor and its page, the frame geometry the editors share, the layout editor, shared pieces, printing (light on white paper, the logo at the top, the logo for printouts), forms from a description and UI texts.
- `docs/development/views.md`: the race views as SlotPilot knows them: the directory of the views (names and ids of those built in, what each entry says a view is and can do, the lookups everything asking about a view uses; the entries of layout packages, loaded by `lib/views/packages.svelte.ts`, and links and presets waiting for them); what the frame keeps and the order of its screens (`shownScreen`); the interface a view is given (`ViewApi`, `ViewContext`, mounting through `ViewHost` and the adapter of the built-in views, one window without isolation); blocks, the small views of a layout (`BlockApi`, `BlockContext`, the directory of the blocks and the forms of their types); the layout format in the UI (`lib/blockLayouts/`: its types, the mirror of the service's rules, the variant a screen shows, the CSS of the grid, what a layout can do, the mark of the layouts built in); drawing a layout (`LayoutView`, a grid for packages and a stack for views built in, `BlockHost`, the blocks built in); the blocks of the race, of times and the kinds of race, of design and of commands; missing blocks; the views and blocks of plugins (`lib/views/pluginModules.ts`: loading, the published interface, errors into the plugin's log); the version (`VIEW_FEATURES`, `has`); the seven views of a grid made of blocks: the TV big screen, the timing tower, the driver cockpit, the cockpit in columns, the sport dials, the chronograph and the vintage board.
- `docs/development/extensions.md`: design values, themes and extension packages: the named colours, fonts and images of the UI with their base values per colour scheme and area, public and internal values, the bundled fonts; the package format and manifest, the `extensions/` folder, the rules and limits a package keeps, import, export and the write lock; the themes built into the program and how to add one; the theme chosen per area and the revision in the status, the theme API, making and changing themes; layouts of race views (the variants, the grid, the blocks, limits and checks, the starter layout, in the store, making and changing them, on and off, the layout API and the revision of the views); certificate designs (the page, the fields, fields that follow others, placeholders in texts, limits and checks, in the store, making and changing them, the API, drawing one, the five designs built in as field designs); applying a theme in the browser (the CSS generator, no flicker, the live switch, the logo); previews of pages in a frame (the sample race, race views as previews, the interface's sample page, the messages between frame and page, previews of other extensions: the layout editor's draft and the blocks it measures).
- `docs/development/plugins.md`: plugins, the packages of the kind `plugin`: the manifest's part (its views, blocks and settings, the role and the features it needs), what a later version runs and how it is refused now (`feature_missing`), versions and features, forms a package describes (and the UI's mirror of them), HTTP targets, the checksum of a package, the files a plugin may hold, the schema; its settings (checked values, kept in the database), the plugin API, serving a plugin's files by its checksum, the log of a plugin; the type file for plugins (`pnpm gen:plugin-types`) and the example plugins.
- `docs/development/operations.md`: backup and restore, automatic backups, the service page and shutdown, logging, the browser after the start, the address for displays, the desktop tray, the packages, the online docs on GitHub Pages, the link check of the docs.

Before changing code, read the file of the area the task touches. **Every change updates, where it is affected, the matching file in `docs/development/`, the handbook (`docs/user/`) and `docs/API.md`, together with the code.**

## Naming rule and confidential material

- **Nothing checked in may name or point to the commercial software or the controller that the legacy connector talks to.** This covers identifiers, crate and feature names, file names, comments, strings, UI labels, tests, docs and commit messages. Call it "legacy" (`slotpilot-cc-legacy`). The two connectors are named "Legacy Arduino Due" and "Legacy USB-Box" everywhere, in every UI language and in logs and docs; their values in track profiles and the protocol are `legacy_arduino_due` and `legacy_usb_box`. Describe the hardware generically, e.g. "Arduino Due, 32 inputs / 15 outputs", not by its vendor variant names.
- `../private/` is local only and does use those names. When carrying text from them into a tracked file, remove the names. Never link to files in `../private/` from tracked files.
- `../private/` also holds the confidential protocol notes. Never commit it or paste its prose. `slotpilot-cc-legacy` implements the protocols in code, limited to what the connectors need.

## License

MIT (full text in `LICENSE`, held by “The SlotPilot contributors”; GPL-3.0-or-later before 2026-12-16). Use the SPDX identifier `MIT` in `Cargo.toml` and `package.json` files.

## Versioning and commits

- **Versions follow [SemVer 2.0.0](https://semver.org/)** (`MAJOR.MINOR.PATCH`). Before 1.0.0, a breaking change raises MINOR.
- **Commit messages follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/)**: `<type>(<scope>)!: <description>`.
  - Types: `feat` and `fix`, plus `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style`.
  - Scope is the crate name without the `slotpilot-` prefix (`core`, `cc`, `cc-sim`, `cc-legacy`, `cc-osrp`, `cc-wiring`, `cc-rpigpio`, `cc-adalight`, `store`, `control`, `server`, `tray`, `ui`), `packaging` for `packaging/` (all package kinds, Arch and Windows included), or `osrp` for the `osrp/` submodule. Leave it out for changes across the whole repo; the workflows in `.github/` are type `ci` without a scope.
  - Mark a breaking change with `!` and a `BREAKING CHANGE:` footer.
- Commit types map to version bumps: `feat` raises MINOR, `fix` raises PATCH, and a breaking change raises MAJOR (MINOR before 1.0.0; `[bump]` in `cliff.toml` makes `git-cliff --bumped-version` follow this).

## Test-driven development

Use [TDD](https://en.wikipedia.org/wiki/Test-driven_development) wherever possible: write a failing test first, write the least code that makes it pass, then refactor with the tests green. Each feature or fix comes with the tests that drove it.

- `slotpilot-core` has no hardware or network code, so all race logic should be built test-first.
- Hardware code is tested without hardware: connectors parse and produce byte streams that tests can feed and check, and `slotpilot-cc-sim` drives the server end to end.
- Tests of the server's HTTP API send requests and read answers through `test_support.rs` (`call`, `request` with a `Login`, `send`, `body_bytes`; refusals checked with `assert_problem`, `problem` and `code_of`), not helpers of their own.
- Skip TDD only where it does not work well, such as the visual look of the race views. Logic in the UI (state, lane filtering, presets, i18n) is still tested.
