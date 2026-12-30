# Testing

How SlotPilot is tested: tests first, what each layer tests and with which helpers, how to run all of it or one piece, what CI runs, and how to try real hardware by hand. [CONTRIBUTING.md](../../CONTRIBUTING.md) has the short list of checks to run before a pull request; [getting-started.md](getting-started.md) says how to install the tools.

The tests sit beside the code in every crate under `crates/` and beside the UI's modules in `ui/src/lib/`. The shared helpers are the fakes behind each connector's `fake` feature, `app::tests::app()` and `test_support.rs` in `crates/slotpilot-server/src/`, and the vectors of the `osrp/` submodule. CI runs from `.github/workflows/ci.yml`.

- [Tests first](#tests-first)
- [The layers](#the-layers): race logic, connectors, OSRP, the simulator, the HTTP API, the store, the UI, the OpenAPI file, the limits file, timing-safe tests, tests by hand
- [Running the tests](#running-the-tests)
- [The other checks](#the-other-checks): formatting, lints, the docs, the dependencies
- [What CI runs](#what-ci-runs)
- [Trying real hardware](#trying-real-hardware)

## Tests first

The project is built test-driven wherever that works:

1. Write a test that fails, because the feature or the fix is not there yet.
2. Write the least code that makes it pass.
3. Clean up, with the tests green.

Every feature and every fix comes with the tests that drove it. For a fix, the failing test is the one that shows the bug.

Tests sit next to the code they test:

- In Rust that is a `#[cfg(test)] mod tests` at the end of each file; a few crates also have integration tests in `tests/`. The server's session is too big for that: its tests are in `crates/slotpilot-server/src/session/tests/`, one file per topic, with the helpers they share in its `mod.rs`.
- In the UI each module in `ui/src/lib/` has a `<name>.test.ts` beside it.

TDD is skipped only where it does not work well, such as the visual look of the race views. Logic in the UI (state, lane filtering, presets, translations) is still tested, so keep it out of the `.svelte` files and in `.ts` (or `.svelte.ts`) modules.

## The layers

### Race logic: `slotpilot-core`

`slotpilot-core` has no hardware, network, file or logging code.

Every pass arrives with a timestamp from the controller's clock (`Timestamp::from_millis`, `Timestamp::from_duration`), never from the computer's clock. So a test builds a race, feeds it passes at chosen times and checks the standings, without waiting and without flaky timing.

All race logic is built this way, test first.

### Connectors: byte streams instead of hardware

The connectors (`slotpilot-cc-*`) turn what a device sends into track events and commands into what the device expects. Their tests need no hardware: they feed bytes in and check the bytes and events that come out.

For the tests of other crates, each hardware connector has a fake device behind its `fake` feature (the crate's own tests have it without the feature):

| Crate | Module | Fakes |
|---|---|---|
| `slotpilot-cc-cockpitxp` | `due::fake`, `usbbox::fake` | `FakeBoard` (Cockpit-XP Arduino Due) and `FakeBox` (Cockpit-XP USB-Box), each over an in-memory stream, with their state in `FakeState` and `FakeBoxState` |
| `slotpilot-cc-osrp` | `fake` | `FakeDevice` over an in-memory stream; `listening()` puts one behind a TCP port on `127.0.0.1`; `FakeAir` and `FakeBle` for Bluetooth LE |
| `slotpilot-cc-adalight` | `fake` | `FakePort` with a `Board`: a plain Adalight board or one running WLED |
| `slotpilot-cc-rpigpio` | `fake` | `FakePi`: pins for tests without a Raspberry Pi |
| `slotpilot-cc-carrera-cu` | `fake` | `FakeCu`: a Carrera Digital Control Unit on an in-memory serial port (`serial()`) or, through `FakeRadio`, over Bluetooth LE, with faults to inject |
| `slotpilot-cc-bepfe` | `fake` | `FakeBox`: a Bepfe-Impulselektronik over an in-memory stream, with its state in `FakeState` |

The server switches these features on in its `[dev-dependencies]` only, so no fake ends up in a release build.

Its `connector.rs` tests have openers that hand out fakes instead of real ports (`fake_cockpitxp_due_opener`, `fake_cockpitxp_usb_box_opener`, `fake_osrp_opener`, `fake_led_opener`, `fake_bepfe_opener`).

The fakes are for tests only; to try SlotPilot without hardware, use the simulator (below).

### OSRP: test vectors and conversations

The OSRP specification lives in the submodule `osrp/` (see [getting-started.md](getting-started.md) for cloning with it). Its `osrp/test-vectors/` are shared by every host and device that speaks OSRP, including the OSC firmware:

- `crc.tsv` and `lines.tsv`: checksums, and lines that must be read or dropped.
  - `line.rs` in `slotpilot-cc-osrp` reads both (`checksums_match_the_test_vectors`, `lines_are_read_as_the_test_vectors_say`).
  - `cfg.rs` tests against the `cfg` ids of the specification and the vectors.
- `sessions/`: whole conversations between a host and a device.
  - `crates/slotpilot-cc-osrp/src/sessions.rs` plays every conversation meant for hosts to the host's state machine, with the test playing the device on a simulated clock (`every_host_vector_plays`).
  - `OSRP_TRACE=1` prints the lines on the wire.

The specification decides; when a vector disagrees with it, the vector is wrong. The connector is tested against the specification, not against a device.

A change to the specification or the vectors is made in the `osrp` repository first; then the new submodule commit is committed here together with the connector change (scope `osrp`).

### The simulator end to end

`slotpilot-cc-sim` is a connector for a track that does not exist. A test (or a key in race control) calls `Simulator::pass`, `sector`, `speed_trap`, `chaos` and so on, and the simulator stamps the events with its own clock. Behind it runs the real server: session, race logic, store and WebSocket.

The server's tests build their app with `app::tests::app()` in `crates/slotpilot-server/src/app/tests/mod.rs`. It is an `App` on:

- a fresh temporary profile folder with the default profiles,
- an in-memory database,
- and the simulator,

with the start lights of the default race profiles switched off so a start starts at once. Commands such as `{"type": "sim_pass", "lane": 0}` then drive a race the way the keyboard does in the browser.

`crates/slotpilot-server/tests/control.rs` goes one step further: it starts the built `slotpilot-server` binary with `--no-browser` and talks to it over standard input and output, as the desktop tray does.

### The sample race

The sample race that previews of the race views show (`crates/slotpilot-server/assets/sample-result.json`, [results.md](results.md#the-sample-race)) is driven on the simulator by the test `the_sample_race_is_driven_on_the_simulator` in `crates/slotpilot-server/src/sample.rs`:

- It builds an `App` like `app::tests::app()`, but with the simulator's clock moved by hand (`Simulator::with_clock`) and the start lights on, so the race takes no real time.
- The race: a four-lane track and an 8-lap race with fuel, four invented drivers with their cars, the five-light countdown, laps with a seeded wobble, a time penalty, a pause and a refuelling stop.
- It takes the saved result with fixed start and end times.
- Every test run drives it and checks that the result still has all the sample needs and is a valid result file; the checked-in file is only written anew on request:

```sh
UPDATE_SAMPLE=1 cargo test -p slotpilot-server the_sample_race_is_driven_on_the_simulator
```

Do so when the result format gains something the previews should show, or when the race should look different (change the drive in the test). Then run `cargo test -p slotpilot-server sample` again: `each_scene_shows_what_it_is_named_after` checks that every scene still shows what it is named after (the countdown with three reds, the pause, four lanes racing with fuel and the penalty, the winner screen). Look at the views with the new file before committing it (`/view/slotpilot-tv?replay=0`). Its lap times and the start lights' hold differ a little from run to run.

### HTTP API: `test_support.rs`

Tests of the HTTP API send requests and read answers through `crates/slotpilot-server/src/test_support.rs`, not through helpers of their own:

- `call(&service, method, path, login, body)`: sends a request with an optional JSON body and returns the status and the JSON answer (`null` when empty). Most tests need only this.
- `request(method, path, login)`: a request builder with the service's `Host` header and the login, for headers or bodies of your own.
  - `send(&service, request)` sends it and returns a `Reply` (status, headers, bytes, `json()`).
- `Login`: `None`, `Cookie(token)` (a browser's session) or `Bearer(token)` (an API token).
  - An `Option<&str>` turns into a cookie login, so `Some(&token)` and `None` work directly.
- `body_bytes(body)`: all bytes of a body.
- Refusals are problems (`users-and-api.md`, "Errors"):
  - `problem(ErrorCode::X)` is the body the service sends for a code without details (`problem_named("x")` by the code's name), to compare a whole answer with.
  - `assert_problem(&reply, ErrorCode::X)` checks a `Reply`: the code's status, `application/problem+json`, `type`, `title`, `status` and a `detail`.
  - `code_of(&body)` is the code of a problem's `type` (the part after `#`), `null` for anything else.
  - `assert_refused_unread(&service, method, path, login, content_type, ErrorCode::X)` sends 3 MiB that are no valid body of any kind and checks the refusal and that not a byte of the body was read: for routes that must check the login before they take a large body in.
- `watched_body(size, byte)`: a body made only as it is read, without a `Content-Length`, and the count of its bytes read so far.
- `HOST` and `ORIGIN`: the address the test service answers at and the origin of its own pages, for the same-origin checks.

Answers are also checked against the OpenAPI description: `openapi::assert_matches` validates a real answer against the schema of its operation. [users-and-api.md](users-and-api.md#tests) lists the tests that keep the description itself valid and complete.

The server's tests carry a small UI and a fake handbook of their own (`crates/slotpilot-server/test-ui/`, `test-docs/`, embedded or copied to a temporary folder), so `cargo test` does not need the handbook built.

### Store: files and databases of installed versions

`slotpilot-store` has integration tests in `crates/slotpilot-store/tests/`:

- `schema.rs` keeps the JSON Schemas in `schemas/` and the profile and extension-manifest parsers in step: every sample is accepted by both or refused by both.
- `installed.rs` reads profiles, an exported result and a database as SlotPilot 0.1.0, the oldest version that is updated, wrote them (`tests/data/v0.1.0/`), and older or newer files where a format changed (`tests/data/before-start-modes/`, `tests/data/v0.2.0-rain/`, `tests/data/v0.3.0-rain/`). `tests/data/series-and-evenings.sql` fills a database of 0.1.0, 0.2.0 or 0.3.0, which kept them alike, with series and race evenings of every kind.
  - SlotPilot is already installed and gets updated, so a change to the database or a file format must migrate what is there; these tests prove it.
  - It also holds a new database to the schema of 0.1.0's database brought up to date and to those of databases of 0.2.0 and 0.3.0 brought up to date (`schema.sql` in `tests/data/v0.2.0/` and `v0.3.0/`), compared entry by entry in `sqlite_master` with the SQL's white space left out.

- `rain_chances.rs` counts how many runs have rain, for the chance of rain the race profile editor shows ([Weather](racing.md#weather)).

How the data of 0.1.0 was made, once (redo it the same way should it ever need to change):

1. `git worktree add <scratch>/v010 v0.1.0`, and in it, with a target folder of its own (`CARGO_TARGET_DIR=<scratch>/target`), a scratch integration test of `slotpilot-store` that calls `Database::open` on a copy of the database an earlier version had made, with users, drivers, a car, a team, a lane, a preset, two results and the command log. That is the migration 0.1.0's service runs first at its start (to schema version 9); its start would also have dropped the command log older than 30 days, so the service itself was not run on it.
2. The same scratch test read the track and race profiles and the exported result of that earlier version and wrote them again with 0.1.0's own `to_json` (its race profiles add `carry_between_heats`; the rest came out byte for byte).
3. The schema of 0.2.0: `git checkout v0.2.0` in the worktree, its service started once on an empty data folder (`SLOTPILOT_DATA_DIR`), and `sql` of `sqlite_master` (without `sqlite_sequence`, in the order of its making) written out. That of 0.3.0 was made without its service: the SQL of its `BASE_SCHEMA` and `MIGRATIONS`, taken from the sources at `v0.3.0`, run by SQLite.
4. The worktree removed with `git worktree remove --force`.

### UI: Vitest and type tests

The UI's logic is tested with [Vitest](https://vitest.dev) in Node: `ui/src/lib/**/*.test.ts` (with `views/`, `appearance/` and `form/`), plus a few elsewhere (`ui/src/certificates/`, `ui/build/`, `ui/scripts/`). `ui/src/lib/testDrivers.ts` makes drivers as the snapshot gives them.

Components are rendered with `svelte/server`, which runs no effects and takes no clicks. The few tests that need those run in a browser: `ui/scripts/component-page.ts` bundles a test page of `ui/src/testPages/` (a component with a service in memory) and opens it with Playwright in the browser the picture scripts use (`findBrowser`), without a port. So `ui/scripts/race-days-page.test.ts`, `results-page.test.ts` and `statistics-page.test.ts` click through these pages, which must throw nothing on the way. Where no Chromium or Chrome is installed such tests are skipped, so look at the count of skipped tests on a new CI runner.

The UI's types of the HTTP API and the WebSocket are generated from the OpenAPI description, never written by hand:

- Type tests in `ui/src/lib/protocol.test.ts` use `expectTypeOf` to hold the names the UI uses (`ClientMessage`, `ServerMessage`, `RaceCommand`, …) to the generated components.
- `pnpm check` type-checks the test files too, so a type test that no longer holds fails there.

### The OpenAPI file and the generated types

Two checks keep the API description and the UI's types in step with the code:

- The test `the_specification_file_is_up_to_date` in `crates/slotpilot-server/src/openapi.rs` fails when `schemas/openapi.json` is not what the code describes. After changing what the API takes or gives, or the version, write it anew:

  ```sh
  UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file
  ```

- CI runs `pnpm gen:api` in `ui/` and fails if `ui/src/lib/api-types.ts` changes (`git diff --exit-code`). So after the file above changed, run it and commit all three: the Rust change, `schemas/openapi.json` and `ui/src/lib/api-types.ts`.

  ```sh
  cd ui
  pnpm gen:api
  git diff --exit-code -- src/lib/api-types.ts   # what CI checks
  ```

- When the race data views get changed with it (`Snapshot`, `Status`, the events), `ui/scripts/plugin-types.test.ts` fails until `pnpm gen:plugin-types` has made the type file for plugins anew (`ui/public/slotpilot-plugin.d.ts`, [plugins.md](plugins.md#the-type-file)); commit it with the three.

### The limits file

The UI checks a form against the service's limits before it sends it: the most laps of a correction or a penalty, the longest run name, the most devices of a track profile and the like. Where the JSON Schemas in `schemas/` or the OpenAPI specification state a limit, the UI and its tests read it there. The others are in `schemas/slotpilot.limits.json`, which the UI reads through `ui/src/lib/limits.ts`: UI code takes such a number from there instead of writing it out.

- The file is made from the service's constants, listed in `crates/slotpilot-server/src/limits.rs`. Its test `the_limits_file_is_up_to_date` fails when the file is not what the code says.
- Texts that name a limit take it as a parameter from `limitParams` (`ui/src/lib/limits.ts`), never as a number of their own ([ui.md](ui.md#ui-texts)).
- After changing a limit, or adding one the UI needs (list it in `limits.rs`), write the file anew and commit it with the change:

  ```sh
  UPDATE_LIMITS=1 cargo test -p slotpilot-server the_limits_file
  ```

The names of the Cockpit-XP Arduino Due's pins that the UI needs come from a file made the same way, `schemas/slotpilot.cockpitxp-due-pins.json` ([controllers.md](controllers.md#pin-names)).

### Timing-safe tests

Tests run many at a time, on busy machines and on slower CI runners (Windows above all), where any thread may not run for a while. A test that passes only when things happen quickly enough fails now and then. So:

- **Wait for what you check, where you check it.** Poll the observable condition with a generous deadline (`until` in `tests/control.rs`, `wait_for_status`, `wait_for_snapshot`, `recv_timeout`), never a fixed sleep. Wait at the place the assertion reads: a pass written to the controller log has not reached the race yet, so a count in `/api/run` waits for the count there.
- **Wait after each step that the next one depends on,** so it is certain what happened before it (which passes a log holds, which board a connection uses).
- **A state that passes by itself** may be over before the test looks, however often it polls. Let the fake hold it until the test has seen it: `away_after_apply` and `keep_after` of the OSRP `FakeState` hold the steps of a firmware update, `FakeCu::hold_at` the countdown of the Control Unit.
- **A check that nothing happens** needs some waiting; wait for something that proves enough happened meanwhile (e.g. the device was asked for its clock twice more), not for a fixed time.
- **Take time from a clock the test controls:** controller timestamps and fake devices' clocks for race timing; for the wall clock the session's `wall_clock`, which its tests set to `ticking_clock`, a second later at every look, so a value read twice where it should be read once differs every time rather than when a second begins in between.
- **Compare only what does not depend on when the test ran,** e.g. a result made anew ends when it is made: compare it without `ended_at`.
- **A deadline in the code under test** (a response timeout) must not count time its thread did not run: check once more after the deadline before giving up, as the Cockpit-XP Arduino Due's link does.
- **Raising a timeout or retrying a test is no fix.** Find what the test races against; reproduce it by running the test in a loop, under load (e.g. `taskset -c 0,1` beside other test runs) or by delaying one side on purpose for a try.

### Tests that only run by hand

A few tests need something CI does not have. They are marked `#[ignore]` and run only with `--ignored`:

| Test | Crate (file) | Needs |
|---|---|---|
| `talks_to_the_firmware_simulator` | `slotpilot-cc-osrp` (`net.rs`) | the OSC firmware's simulator `osc_sim` |
| `finds_a_device_announced_on_this_machine` | `slotpilot-cc-osrp` (`discovery.rs`) | a network interface with multicast |
| `measure_a_hundred_thousand_laps` | `slotpilot-store` (`lap_log/tests.rs`) | time; it prints what it measured |
| `measure_reading_and_deleting_two_hundred_thousand_laps` | `slotpilot-store` (`lap_log/tests.rs`) | the same |
| `measure_the_activity_of_many_laps` | `slotpilot-store` (`activity/tests.rs`) | the same |
| `measure_the_facts_of_many_laps` | `slotpilot-store` (`fun_facts/tests.rs`) | the same |
| `piper_speaks_a_wav_file` | `slotpilot-server` (`speech.rs`) | Piper and a voices folder with a German voice in `SLOTPILOT_TEST_PIPER_VOICES` |

How to run each:

- `talks_to_the_firmware_simulator` talks to the real core of the OSC firmware. Build its simulator `osc_sim` from the `host/` folder of [firmware-osc](https://github.com/element54/firmware-osc), start it with cars passing pin 4, then:

  ```sh
  OSRP_SIM=127.0.0.1:7350 cargo test -p slotpilot-cc-osrp -- --ignored
  ```

- `finds_a_device_announced_on_this_machine`: the command above runs it too; `cargo test -p slotpilot-cc-osrp finds_a_device -- --ignored` runs it alone, without the simulator.
- `measure_a_hundred_thousand_laps`, `measure_reading_and_deleting_two_hundred_thousand_laps`, `measure_the_activity_of_many_laps` and `measure_the_facts_of_many_laps`, with a release build:

  ```sh
  cargo test -p slotpilot-store --release measure_ -- --ignored --nocapture
  ```

- `piper_speaks_a_wav_file`:

  ```sh
  SLOTPILOT_TEST_PIPER_VOICES=<voices-folder> cargo test -p slotpilot-server piper_speaks -- --ignored
  ```

The race views and the certificate designs are compared by pictures, not by tests: `pnpm viewshots` takes every view and every design the same way each time and compares two runs pixel by pixel ([building.md](building.md#comparing-the-race-views)). Its list of pictures, the result file the certificates show and its comparison are tested with Vitest (`ui/scripts/viewshots-lib.test.ts`).

How the pages fit common screen sizes is checked by hand with `pnpm sizecheck` ([building.md](building.md#checking-the-screen-sizes)). Its list of pages, which has to have every page and built-in race view, and its report are tested with Vitest (`ui/scripts/sizecheck-lib.test.ts`).

The scripts of the check before a release run by hand too: `pnpm update-test`, `pnpm series-test`, `pnpm rule-check` and `pnpm soak` ([releasing.md](releasing.md#before-a-release-the-check)). Their arguments, comparisons, numbers and reports are tested with Vitest (`ui/scripts/update-test-lib.test.ts`, `series-test-lib.test.ts`, `rule-check-lib.test.ts`, `soak-lib.test.ts`); the rest needs a running service.

`espeak_ng_speaks_a_wav_file` is not ignored: it runs eSpeak NG when it is installed and skips itself otherwise.

`cargo test -p slotpilot-store --release` checks the built-in themes as a release build embeds them (a debug build reads them from `builtin/extensions/`); CI does not run it, so run it after changing a built-in theme.

## Running the tests

Rust, from the repository root:

```sh
cargo test                                   # everything
cargo test -p slotpilot-core                 # one crate
cargo test -p slotpilot-core <name>          # tests whose name contains <name>
cargo test -p slotpilot-cc-osrp every_host_vector_plays
cargo test -p slotpilot-cc-osrp -- --ignored  # only the crate's ignored tests (see above)
```

The UI, from `ui/`:

```sh
pnpm test                    # all of Vitest, once
pnpm test protocol           # only test files whose path contains "protocol"
pnpm vitest run -t "<name>"  # only tests whose name matches
pnpm vitest                  # watch mode: runs the tests again on every change
pnpm check                   # svelte-check and tsc, test files included
```

## The other checks

Tests are one part. CI also checks formatting, lints, the docs and the dependencies, and so should you before a pull request. The full list is in [CONTRIBUTING.md](../../CONTRIBUTING.md#before-you-open-a-pull-request); what each one is for:

- `cargo fmt --check` and `pnpm format:check`: formatting.
  - rustfmt; Prettier with `prettier-plugin-svelte` and `ui/.prettierrc.json`: single quotes, 100 columns.
  - `cargo fmt` and `pnpm format` fix it.
  - Commits that only reformat in bulk are listed in `.git-blame-ignore-revs`, so `git blame` skips them after `git config blame.ignoreRevsFile .git-blame-ignore-revs`.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: lints, tests included. Any warning fails CI.
- `pnpm check`: the types of the UI.
- `pnpm build`: the UI builds, and the packages it ships have licences that are allowed ([below](#dependencies-licences-of-the-uis-packages)).

### The docs: mdBook and lychee

The handbook must build, and the links and anchors between the docs must resolve. From the repository root:

```sh
mdbook build docs/user
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'
```

lychee takes its options from `lychee.toml` in the folder it runs in:

- It checks offline, so only links between the files and their anchors, never links to other sites (those break without a change here).
- The globs include the built handbook, so build it first.
- To check a few files while you write, give lychee only those, e.g. `lychee 'docs/development/*.md'`.

[operations.md](operations.md#link-check) has the details.

### Dependencies: `cargo deny`

```sh
cargo deny check advisories licenses
```

It fails:

- on known vulnerabilities and on unsound or unmaintained crates in `Cargo.lock`,
- and on any crate whose licence `deny.toml` does not allow.

`deny.toml` lists the licences allowed; MPL-2.0 is allowed only for the crates named there.

A new advisory can fail CI without any change in the repository. Then update the crate, or, if the advisory does not affect SlotPilot, add its id to `ignore` in `deny.toml` with the reason.

Install the tool with `cargo install --locked cargo-deny` (CI uses 0.22.3); the advisory check downloads the advisory database. CI adds `--all-features`, so the dependencies behind every feature are checked too.

### Dependencies: licences of the UI's packages

`pnpm build` checks the licences of the npm packages that end up in the bundle, the ones shipped (`ui/build/licenses.ts`, the plugin that writes `licenses.json` for the about page). It fails on a package:

- whose `package.json` states no licence,
- whose licence `licensePolicy` in `ui/vite.config.ts` does not allow (the same list as `deny.toml`; of a choice, `MIT OR Apache-2.0`, one allowed is enough; a licence for one package only under `exceptions`, as LGPL-3.0 for the HEIC decoder `libheif-js`, see [ui.md](ui.md#ui-licences)),
- or that comes without a licence file, or without one `licensePolicy.files` names for it.

Packages only the build and the tests use are not checked: they are not shipped.

### Dependencies: `cargo machete`

```sh
cargo machete --with-metadata
```

It fails on a dependency in a crate's `Cargo.toml` that no code of the crate names; neither Cargo nor clippy warns about those. Remove the line (and commit `Cargo.lock`).

- `--with-metadata` reads the crates with `cargo metadata`: so dev- and build-dependencies count too, and a crate whose library has another name than its package (`md-5` is `md5`) is found.
- It does not read `build.rs`. A build-dependency only `build.rs` uses goes into the crate's `[package.metadata.cargo-machete] ignored`, as in `slotpilot-tray`.

Install the tool with `cargo install --locked cargo-machete@0.10.1` (the version CI uses).

## What CI runs

`.github/workflows/ci.yml` (CI) checks every push to any branch and every pull request from a fork; it also runs by hand and when the release workflow calls it. A pull request from a branch of this repository is checked by the push of that branch: its own run skips every job, so nothing runs twice. A newer push to the same branch or pull request cancels a run still going. The README's badge shows it.

The steps of the checks are written once, in `.github/workflows/checks.yml`, a reusable workflow that `ci.yml` calls with the runner to use.

No CI job runs on macOS: GitHub often cancels macOS jobs for want of a runner, which held up releases. The `macos` job compiles and lints the code of all crates for macOS (Apple silicon) on Linux instead, without linking or running it, so nothing on macOS is tested; people build the app themselves (the handbook's [macOS page](../user/src/operations/installation/macos.md)).

SQLite and ring compile C code for the target, which Linux's own compiler cannot do for macOS. `packaging/macos/lint.sh` therefore downloads [Zig](https://ziglang.org/) into `dist/tools/`, whose `zig cc` brings the headers of macOS along, and hands it to the build scripts through `packaging/macos/zig-cc.sh`, which leaves out the options Zig does not take.

| Job | Workflow | Runs on | What it does |
|---|---|---|---|
| Checks (`check`) | `ci.yml` | Linux x86_64 (`ubuntu-24.04`), Linux aarch64 (`ubuntu-24.04-arm`), Windows x86_64 (`windows-2025`) | The UI first, then Rust (steps below). |
| macOS code, compiled on Linux (`macos`) | `ci.yml` | Linux | `packaging/macos/lint.sh` with the latest stable: `cargo clippy --workspace --all-targets --locked --target aarch64-apple-darwin -- -D warnings`, with Zig 0.17.1 as the C compiler for macOS. Locally, on Linux x86_64, add the target first: `rustup target add aarch64-apple-darwin`. |
| Minimum Rust version (`msrv`) | `ci.yml` | Linux | `cargo check --workspace --all-targets --locked` with the `rust-version` read from `Cargo.toml`. |
| Advisories and licences (`deny`) | `ci.yml` | Linux | cargo-deny 0.22.3 with the latest stable Rust: `cargo deny --all-features check advisories licenses`. The licences of the UI's packages are checked by `pnpm build` in Checks. |
| Unused dependencies (`unused`) | `ci.yml` | Linux | cargo-machete 0.10.1 with the latest stable Rust: `cargo machete --with-metadata`. |
| Handbook (`handbook`) | `ci.yml` | Linux | mdBook 0.5.4, `packaging/check-mdbook.sh`, `mdbook build docs/user`, then lychee 0.24.2 on the docs. |

The runners are named by their image version, never `-latest`, so a new image comes with a change to the workflows ([releasing.md](releasing.md#raising-the-pinned-tools)).

The steps of Checks (`check`):

1. The UI: `pnpm install --frozen-lockfile`, `pnpm gen:api` with the diff check, `format:check`, `check`, `test`, `build`.
2. Then Rust with the latest stable: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked --no-fail-fast`, which goes on after a crate with a failing test, so one run shows every failure.

`--locked` means `Cargo.lock` must already be up to date: commit it with every change to a `Cargo.toml`.

The UI is built before the Rust tests on purpose: debug builds of the service serve `ui/dist/` from disk, so the Rust tests on CI see the real UI.

Two more workflows test what CI does not:

- `.github/workflows/packages.yml` builds the archives, packages and installers for Linux and Windows and tries them: installs, starts, upgrades and removes them, in containers and on throwaway runners.
  - It runs on pushes that change the packaging (the paths are in [Between releases](releasing.md#between-releases)), weekly, and for every release.
  - Its job "Check the scripts" runs shellcheck on the scripts and `packaging/test/version.sh`, which tries `packaging/version.sh` in throwaway repositories.
  - See [building.md](building.md) and [operations.md](operations.md#tests); the scripts are in `packaging/test/`.
- `.github/workflows/pages.yml` checks the links of the online docs with lychee before it publishes them ([releasing.md](releasing.md)).

## Trying real hardware

Automated tests never touch real hardware. To check a controller, a sensor or a new firmware, use the service's own tools, logged in as an administrator, in setup:

- **Test connector** (**Admin** → **Track & devices**) connects one device with settings you type in: Cockpit-XP Arduino Due, Cockpit-XP USB-Box, an OSRP device on a port, the network or Bluetooth LE, the Raspberry Pi's GPIO pins, or a simulator.
  - It logs every input change with the device's time, and the raw bytes if you want them.
  - It lets you switch outputs and set up pins.
  - Use it to find out which input a sensor is on before you write a track profile.
- **Test track profile** (**Admin** → **Track & devices**) shows the chosen track profile's wiring live, device by device and lane by lane, switches the relays by hand and measures how long a pass takes to reach each display.

How to use them is in the handbook, [Testing the wiring](../user/src/operations/hardware.md#testing-the-wiring); how they work is in [controllers.md](controllers.md#testing-the-wiring).

Two more aids for a device that misbehaves:

- Start the service with `--controller-log <folder>` to write everything said with the devices to a file per start (see the handbook's [Connector log](../user/src/operations/logs.md#connector-log)). `-vv` prints every track event on the console.
- For OSRP devices, the OSC firmware's simulator `osc_sim` stands in for a real board on the network; the ignored test above uses it.

Without any hardware, race on the simulator: see [Drive the simulator](getting-started.md#drive-the-simulator).
