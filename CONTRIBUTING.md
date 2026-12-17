# Contributing to SlotPilot

SlotPilot is an open-source race management system for slot-car tracks, running on Windows, macOS, Linux and Raspberry Pi. Contributions are welcome: bug reports, fixes, features, translations and documentation.

## Where things are

- [README](README.md): a short showcase of SlotPilot, with links into the docs
- [Handbook](docs/user/src/SUMMARY.md) (`docs/user/`, online at https://element54.github.io/slotpilot/ for each release and for `main` under `dev/`): installing, running and using SlotPilot
- [Developer documentation](docs/development/README.md) (`docs/development/`): how the code works, area by area
- [API for other programs](docs/API.md) (`docs/API.md`)
- [OSRP](https://github.com/element54/osrp), the Open Slot Racing Protocol: specification and test vectors, included here as the submodule `osrp/`
- [OSC firmware](https://github.com/element54/firmware-osc) for OSRP devices: a repository of its own
- GitHub's templates in `.github/`: the issue forms (`ISSUE_TEMPLATE/`) and the pull request template (`pull_request_template.md`); the security policy is [SECURITY.md](SECURITY.md)

## Issues and questions

[Open an issue](https://github.com/element54/slotpilot/issues/new/choose) with one of its forms: a bug report, a feature request, a hardware report if you tried SlotPilot on a real track, or a question if the handbook does not answer it. Report a security vulnerability privately instead, as [SECURITY.md](SECURITY.md) describes.

## Building and running

[Getting started](docs/development/getting-started.md) walks from a fresh machine to a running development setup (Rust, Node and pnpm, mdBook 0.5.4, lychee 0.24.2, a clone with `--recurse-submodules`, a scratch `SLOTPILOT_DATA_DIR`). [Building](docs/development/building.md) covers release builds and the packages.

## Before you open a pull request

CI runs these checks; run them locally first. [Testing](docs/development/testing.md) explains the tests and what each check is for.

From the repository root:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check advisories licenses   # cargo install --locked cargo-deny
mdbook build docs/user
lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'
```

The last one checks the links and anchors between the docs, offline, with [lychee](https://lychee.cli.rs) 0.24.2 and the options in `lychee.toml`; it needs the handbook built first with mdBook 0.5.4. CI runs `cargo deny`, the handbook build and lychee on Linux only; everything else on Linux, Windows and macOS.

From `ui/`:

```sh
pnpm install --frozen-lockfile
pnpm gen:api && git diff --exit-code src/lib/api-types.ts
pnpm format:check
pnpm check
pnpm test
pnpm build
```

If you change what the HTTP API or the WebSocket takes or gives, write the specification anew with `UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file`, run `pnpm gen:api` in `ui/`, and commit both files with the change. `ui/src/lib/api-types.ts` is generated; never edit it by hand.

## Tests first

Use test-driven development wherever it works: write a failing test, write the least code that makes it pass, then refactor with the tests green. Every feature and fix comes with the tests that drove it. Race logic in `slotpilot-core` is built test-first; hardware code is tested without hardware (connectors turn byte streams into events, which tests can feed and check). Only things like the visual look of the race views go without tests; logic in the UI is still tested.

## Commits

Commit messages are in English and follow [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/): `<type>(<scope>)!: <description>`.

- Types: `feat`, `fix`, `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style`.
- The scope is the crate name without the `slotpilot-` prefix (`core`, `server`, `ui`, `store`, `cc-osrp`, …), `packaging` for `packaging/`, or `osrp` for the submodule. Leave it out for changes across the whole repository; changes to `.github/` workflows are `ci` without a scope.
- Mark a breaking change with `!` and a `BREAKING CHANGE:` footer that says what breaks.

Versions follow [SemVer](https://semver.org/): `feat` raises the minor version, `fix` the patch version, a breaking change the major version (the minor version before 1.0.0). [CHANGELOG.md](CHANGELOG.md) is generated from the commit messages with [git-cliff](https://git-cliff.org), so write the description for the people who read the changelog. [Releasing](docs/development/releasing.md) has the details and the release steps.

## Documentation

Keep the documentation in step with every change, in the same pull request:

- the handbook (`docs/user/`) for anything users see or do,
- the developer documentation (`docs/development/`) for how the code works,
- `docs/API.md` for the API for other programs.

The handbook's introduction is the short overview of what SlotPilot does, with pictures and links; the details are on the topic pages. The README shows a few highlights, so keep its claims true to the handbook.

## Naming and legacy hardware

SlotPilot supports controllers of an existing commercial race system through its "legacy" connectors. Nothing in the repository may name or point to that commercial software or its controller hardware: not in code, identifiers, file names, comments, strings, UI texts, tests, docs or commit messages. Call them "legacy" (the connectors are "Legacy Arduino Due" and "Legacy USB-Box"), and describe hardware generically, e.g. "Arduino Due, 32 inputs / 15 outputs".

Do not describe or document the protocols these legacy controllers speak. The connector `slotpilot-cc-legacy` implements them in code, limited to what it needs. Open protocols such as [OSRP](https://github.com/element54/osrp) are documented as usual.

## Licence

SlotPilot is licensed under the [MIT License](LICENSE). By contributing, you agree that your contributions are licensed under the same licence.
