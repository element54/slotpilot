# macOS

This page shows how to build SlotPilot yourself and run it on macOS 11 and later, on Macs with Apple silicon or with an Intel processor. The releases have no ready-made app for macOS.

You need the Terminal, but you don't need to know how to program. Most of the time goes into waiting while the tools and SlotPilot build.

> **Note:** These steps have not been tried on a Mac yet. If one of them fails, please [report it](https://github.com/element54/slotpilot/issues).

## What you need

Install these tools once, in the Terminal:

1. **Xcode command line tools** (with Git and a C compiler): `xcode-select --install`, then follow the window that opens.
2. **Rust** 1.100 or newer, with rustup: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, and accept the defaults. Then open a new Terminal window; `cargo --version` shows the version.
3. **Node.js 24.24.0**: the macOS installer from [nodejs.org](https://nodejs.org/dist/v24.24.0/) (`node-v24.24.0.pkg`). Then switch on pnpm, which comes with it, with `sudo corepack enable`. pnpm fetches its right version (12.24.0) by itself.
4. **mdBook 0.5.4**, for the handbook: `cargo install mdbook --version 0.5.4 --locked`. It must be exactly this version.
5. **jq**: from macOS 15 on it is there already (`jq --version`). On older macOS, install it, e.g. with [Homebrew](https://brew.sh): `brew install jq`.

## Getting the source

Fetch the source and choose the release you want to build. The [releases](https://github.com/element54/slotpilot/releases) page lists them.

```sh
git clone --recurse-submodules https://github.com/element54/slotpilot.git
cd slotpilot
git checkout v<version>        # the release you want, e.g. v0.2.0
git submodule update --init
```

Without `git checkout`, you build the newest development state.

## Building

All commands run in the `slotpilot` folder.

1. Build the browser pages and the handbook:

   ```sh
   cd ui
   pnpm install --frozen-lockfile
   pnpm build
   cd ..
   mdbook build docs/user
   ```

2. Build the programs, for your kind of Mac (Apple menu → **About This Mac** shows an Apple chip or an Intel processor):

   ```sh
   packaging/build.sh aarch64-apple-darwin    # Apple silicon (M1 and later)
   packaging/build.sh x86_64-apple-darwin     # Intel
   ```

   Run only the line for your Mac. The first build takes a while. The programs are then in `dist/stage/aarch64-apple-darwin/` (or `x86_64-apple-darwin/`).

3. Make the app, with the same name as in step 2:

   ```sh
   packaging/macos/build.sh aarch64-apple-darwin
   ```

   This makes a disk image in `dist/packages/`.

4. Open that folder with `open dist/packages`, open the disk image (the newest, if there are several) and drag **SlotPilot** to **Applications**.

## First start

1. Open SlotPilot in **Applications**.
2. Allow the access it asks for:
   - the local network, to reach controllers and start lights in it and to show races on other devices;
   - Bluetooth, the first time a track uses it.

An app you built yourself is not signed with a paid certificate, but it carries no mark of a download either. So macOS normally opens it without asking. If macOS says that it could not verify SlotPilot:

1. Choose **Done**.
2. Open System Settings → Privacy & Security, scroll to the message about SlotPilot, choose **Open Anyway** and confirm.

Up to macOS 14, right-click the app and choose **Open** instead.

SlotPilot then sits in the menu bar (not in the Dock): this is the tray. It runs the service and, by default, opens the start page in the browser. See [Service and tray](../service-and-tray.md).

<!-- screenshot: macOS menu bar with SlotPilot's menu open -->

### Without the app

You can also skip step 3 and 4 of [Building](#building) and start the tray from the Terminal:

```sh
dist/stage/aarch64-apple-darwin/slotpilot-tray
```

It runs as long as the Terminal window stays open. macOS then asks for the access on behalf of the Terminal.

## Start at login

Switch on **Start at login** in the tray's menu. Leave the app in **Applications**: the entry starts it from there.

## Where the data is

The data is in `~/Library/Application Support/SlotPilot`. **Open data folder** in the tray's menu opens it. See [where the data is](../installation.md#where-the-data-is).

## Updating

1. Make a backup first, as described in [Updates](../updates.md#before-you-update).
2. Fetch the new release in the `slotpilot` folder:

   ```sh
   git fetch --tags
   git checkout v<version>        # the new release
   git submodule update --init
   ```

3. Build again: all the steps of [Building](#building). Before step 4, choose **Quit** in the tray's menu. Then drag the new app to **Applications** and let Finder replace the old one.

The data stays; see [Updates](../updates.md#macos).

## Uninstalling

See [Uninstalling](../installation.md#uninstalling). You can also delete the `slotpilot` folder with the source.
