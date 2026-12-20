# Getting started

From a fresh machine to a running development setup: the tools to install, the first build, the service with a scratch data folder, the first administrator, the simulator and the UI with hot reload. [CONTRIBUTING.md](../../CONTRIBUTING.md) has the short version and the rules for pull requests; this page walks through it.

The steps, in order:

1. [What to install](#what-to-install): Rust, Node.js and pnpm, mdBook and lychee.
2. [Clone the repository](#clone-the-repository) with its submodule.
3. [The first build](#the-first-build): the UI, the handbook and the service.
4. [Start the service](#start-the-service) with a scratch data folder.
5. [Create the first administrator](#create-the-first-administrator).
6. [Drive the simulator](#drive-the-simulator) from the keyboard.
7. [Work on the UI with hot reload](#work-on-the-ui-with-hot-reload).
8. [The tray](#the-tray).

[Where to read next](#where-to-read-next) points on to the rest of the developer docs.

## What to install

The versions below are the ones the repository pins or CI uses. Newer versions of Rust and Node usually work; pnpm, mdBook and lychee should match exactly.

| Tool | Version | Pinned in | Needed for |
|---|---|---|---|
| Rust (with `rustfmt` and `clippy`) | 1.100 or newer | `rust-version` in `Cargo.toml` | the service, the tray, the tests |
| Node.js | 24.24.0 | `NODE_VERSION` in `.github/workflows/checks.yml` and `packages.yml` | the browser UI |
| pnpm | 12.24.0 | `packageManager` in `ui/package.json` | the browser UI |
| mdBook | 0.5.4 | the workflows, `packaging/check-mdbook.sh` | the handbook |
| lychee | 0.24.2 | `ci.yml` and `pages.yml` | the link check of the docs |
| cargo-deny | 0.22.3 | `ci.yml` | the check of advisories and licences |
| cargo-machete | 0.10.1 | `ci.yml` | the check for unused dependencies |
| Git | any | | the clone and its submodule |

### Rust

Install Rust with [rustup](https://rustup.rs). Its default profile includes `rustfmt` and `clippy`. The workspace needs at least Rust 1.100 (`rust-version` in `Cargo.toml`); CI builds with the latest stable and checks that 1.100 still compiles everything, so the latest stable is the right choice for daily work:

```sh
rustup update stable
cargo --version
```

Releases are built with one fixed version, 1.100.1 (`RUST_VERSION` in `.github/workflows/packages.yml`); see [building.md](building.md).

You also need a C compiler: a few crates compile C code from bundled sources (SQLite, libdbus for Bluetooth LE on Linux, the cryptography of the voice downloads).

- On Linux that is `gcc` or `clang` (`build-essential` on Debian and Ubuntu).
- On macOS the Xcode command line tools.
- On Windows the MSVC build tools that rustup asks for anyway.

No other system libraries are needed, on any system:

- The serial port crate is built without libudev.
- libdbus is compiled from its sources (no `libdbus-1-dev` or `pkg-config`).
- The GPIO pins of the Raspberry Pi are read in pure Rust, and images are decoded in pure Rust.

CI installs no system packages for building and testing.

### Node.js and pnpm

The UI in `ui/` is built with Node.js and pnpm. CI uses Node 24.24.0; install Node 24 from [nodejs.org](https://nodejs.org) or your package manager.

pnpm's version is pinned in the `packageManager` field of `ui/package.json` (`pnpm@12.24.0`). You don't have to install exactly that version: any recent pnpm reads the field and runs the pinned version inside `ui/`. Either of these works:

```sh
corepack enable            # Corepack comes with Node 24 and follows packageManager
npm install --global pnpm  # or install pnpm itself; it switches to the pinned version in ui/
```

Check it from `ui/`:

```sh
cd ui
pnpm --version   # 12.24.0
```

### mdBook and lychee

The handbook in `docs/user/` is an [mdBook](https://rust-lang.github.io/mdBook/). Install exactly 0.5.4: `packaging/check-mdbook.sh` refuses any other version ([building.md](building.md#the-handbook) says why). A prebuilt binary from mdBook's releases page works, or:

```sh
cargo install mdbook --version 0.5.4 --locked
packaging/check-mdbook.sh   # from the repository root; silent when the version is right
```

[lychee](https://lychee.cli.rs) 0.24.2 checks the links and anchors between the docs. Install a prebuilt binary from its releases page or your package manager. [testing.md](testing.md) says how to run it.

`packaging/check-mdbook.sh` and the packaging scripts need `jq` as well.

## Clone the repository

The OSRP specification and its test vectors are a Git submodule, `osrp/` (from [element54/osrp](https://github.com/element54/osrp)). The tests of `slotpilot-cc-osrp` read the test vectors from it, so `cargo test` fails without it. Clone with the submodule:

```sh
git clone --recurse-submodules https://github.com/element54/slotpilot.git
cd slotpilot
```

In a clone made without `--recurse-submodules`, fetch it afterwards:

```sh
git submodule update --init
```

## The first build

Build the UI first, then the service. All commands run from the repository root:

```sh
pnpm --dir ui install
pnpm --dir ui build          # into ui/dist/
mdbook build docs/user       # the handbook, into docs/user/book/ (optional for development)
cargo build                  # the service, the tray and every other crate
```

Why the UI first: the service serves the built UI from `ui/dist/`.

- A debug build reads the files from disk at run time, so after a later `pnpm --dir ui build` a reload in the browser shows the new UI without recompiling the service.
- A release build embeds them in the binary; [building.md](building.md) explains what that means.

The handbook at `/docs` works the same way: without `mdbook build docs/user`, `/docs` only says how to build it.

The first `cargo build` may warn "no third-party licences for the about page". It is harmless for development; `cargo fetch --locked` makes it go away ([building.md](building.md#third-party-licences) explains it).

## Start the service

Start the service with a scratch data folder, so your real profiles, users and results stay untouched. `SLOTPILOT_DATA_DIR` sets the data folder, which holds the profiles and the database `slotpilot.db` (users, sessions, settings and more); the service creates it if it is missing.

On Linux and macOS:

```sh
SLOTPILOT_DATA_DIR=/tmp/slotpilot-dev cargo run -p slotpilot-server -- --no-browser
```

In PowerShell on Windows:

```powershell
$env:SLOTPILOT_DATA_DIR = "$env:TEMP\slotpilot-dev"
cargo run -p slotpilot-server -- --no-browser
```

`--no-browser` keeps the service from opening a browser on its own machine once it listens, which it does by default. Leave it out if you like that. Other options:

- `SLOTPILOT_ADDR` changes the address the service listens on. The default `0.0.0.0:8080` is reachable from the local network; `SLOTPILOT_ADDR=127.0.0.1:8080` keeps it on your machine.
- `-v`, `-vv` and `-vvv` log more on the console; `RUST_LOG` (such as `slotpilot_server=debug,warn`) overrides them.
- `cargo run -p slotpilot-server -- --help` lists the rest.

To start over with an empty installation, stop the service and delete the scratch folder.

## Create the first administrator

Open http://localhost:8080. Until the first administrator exists, every address shows only the page that creates them. Enter a user name and a password; after that you are logged in as administrator.

Watching the race views needs no login; race control, profile selection and simulated passes do.

If you forget the password, reset it on the same machine, with the same `SLOTPILOT_DATA_DIR`. It prints a new random password and works whether the service runs or not:

```sh
SLOTPILOT_DATA_DIR=/tmp/slotpilot-dev cargo run -p slotpilot-server -- reset-password <username>
```

## Drive the simulator

A fresh data folder comes with a track profile for two lanes on the built-in simulator, so you can race without track hardware. On the **Race** page, logged in, the keyboard plays the track:

- **1** to **8**: a car of that lane passes the start/finish line (hold the key to keep it on the sensor, for example to refuel).
- The top letter row from **Q**: that lane passes its next timing point.
- **Alt** with a digit: the car stands at that lane's refuel point while you hold the keys.
- **Shift** with a digit: that lane's chaos button; **Shift** + **0** one without a lane.
- **Enter** starts, **Space** pauses and resumes, **?** lists all shortcuts.

The handbook's [Your first race with the simulator](../user/src/getting-started/first-race.md) walks through a practice and a race with them.

## Work on the UI with hot reload

For UI work, keep the service running and start Vite's dev server in a second terminal:

```sh
pnpm --dir ui dev
```

Open the address Vite prints (by default http://localhost:5173). Changes to the UI show at once, without a build.

The dev server forwards `/ws`, `/api` and `/docs` to the service at `127.0.0.1:8080` (`ui/vite.config.ts`), so the service must run there; with `SLOTPILOT_ADDR` set to another port, the forwarding finds nothing.

Changes to the Rust code need the service restarted: stop it and run `cargo run` again.

## The tray

The desktop tray starts the service as its child. Build the service first, since the tray runs `target/debug/slotpilot-server`:

```sh
cargo build -p slotpilot-server
cargo run -p slotpilot-tray
```

When you try it, set `SLOTPILOT_DATA_DIR`, `SLOTPILOT_ADDR` and `XDG_CONFIG_HOME` to scratch values, else it uses your real data and autostart (see [Desktop tray](operations.md#desktop-tray)).

## Where to read next

- [README.md](README.md) in this folder: the index of the developer docs, one file per area. Read the file of the area you are going to change before changing it.
- [architecture.md](architecture.md): the crates and how they fit together.
- [testing.md](testing.md): the tests and checks to run before a pull request.
- [building.md](building.md): release builds, the packages and the online docs.
- [releasing.md](releasing.md): versions, the changelog and releases.
- [CONTRIBUTING.md](../../CONTRIBUTING.md): commits, tests first and documentation.
