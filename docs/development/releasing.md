# Releasing

How a version of SlotPilot gets out: choosing the version number, raising it, the changelog, the tag, and what the workflows do after it.

Most of it is automated:

1. A person picks the version, raises it, regenerates the changelog and pushes a tag.
2. GitHub Actions tests, builds, publishes with the changelog's section as the release notes and puts the docs online.

The pieces live in the root `Cargo.toml` (the version), `cliff.toml` and `CHANGELOG.md` (the changelog), `packaging/release-notes.sh` and `packaging/version.sh`, and the workflows `.github/workflows/release.yml`, `ci.yml`, `packages.yml` and `pages.yml`.

- [Version numbers](#version-numbers)
- [Raising the version](#raising-the-version)
- [The changelog](#the-changelog)
- [Tagging](#tagging)
- [What the release workflow does](#what-the-release-workflow-does)
- [Between releases](#between-releases)
- [Raising the pinned tools](#raising-the-pinned-tools)

There has been no release yet. The workspace version is 0.1.0, so the first release is tagged `v0.1.0` without raising the version first. Its changelog section is a short summary instead of the list of commits (see [The changelog](#the-changelog)).

## Version numbers

Versions follow [SemVer 2.0.0](https://semver.org/): `MAJOR.MINOR.PATCH`. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (see [CONTRIBUTING.md](../../CONTRIBUTING.md#commits)), and their types decide the next version:

| Commits since the last release | Next version from 1.0.0 on | Before 1.0.0 |
| --- | --- | --- |
| a breaking change (`!` after the type, `BREAKING CHANGE:` footer) | MAJOR (2.0.0 after 1.4.2) | MINOR (0.5.0 after 0.4.2) |
| `feat` | MINOR (1.5.0 after 1.4.2) | MINOR |
| `fix` | PATCH (1.4.3 after 1.4.2) | PATCH |
| only `docs`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `style` | no version of their own; they go out with the next release | |

The biggest step wins: one `feat` among twenty `fix` commits makes a MINOR release.

### `git-cliff --bumped-version`

Pick the version from the table. `git-cliff --bumped-version` suggests one by the same rules (`[bump]` in `cliff.toml`):

- `v0.1.0` while there is no tag,
- then MINOR for a breaking change before 1.0.0 and MAJOR from 1.0.0 on.

Check its suggestion against the table:

- It also suggests a PATCH release when only `perf` commits came since, where the table needs no release at all.
- When only commits that the changelog leaves out came since (`docs`, `refactor`, `build`, `test`, `ci`, `chore`, `style`, none of them breaking), it warns "There is nothing to bump" and prints the current version.

### Pre-releases and development versions

A pre-release carries a suffix, such as `1.3.0-rc.1` (tag `v1.3.0-rc.1`).

- It is published as a GitHub pre-release and its docs never become `latest/` (below).
- Its changelog section and release notes are made like those of a release (below).
- Once the tag exists, the changelog folds its commits into the next version.

Builds of anything but the tagged commit get a development version from `packaging/version.sh`, e.g. `0.1.0-dev.202612141830.0123abc` in file names. The Debian and Arch versions sort it before the release, so the release replaces it. See [building.md](building.md).

## Raising the version

The version lives in one place: `version` in `[workspace.package]` of the root `Cargo.toml`.

- Every crate takes it from there (`version.workspace = true`).
- The service shows it on the about page and in `GET /api/about`.
- The tray and the packages take it from the same place.

Three generated files carry it too and must change with it:

- `Cargo.lock` records each crate's version. CI builds with `--locked`, so a stale lock file fails every job. Any `cargo` command that builds updates it, such as the test in the next point.
- `schemas/openapi.json` carries the version (`info.version`); the test `the_specification_file_is_up_to_date` fails until it is written anew.
- `ui/src/lib/api-types.ts` is made from that file; CI fails if it is not made anew.

So, from the repository root, after changing the version in `Cargo.toml`:

```sh
UPDATE_OPENAPI=1 cargo test -p slotpilot-server the_specification_file
pnpm --dir ui gen:api
git diff --stat   # Cargo.toml, Cargo.lock, schemas/openapi.json, perhaps ui/src/lib/api-types.ts
```

`ui/package.json` has a `version` field too (0.1.0). Nothing in the build reads it, and no rule says whether it follows the workspace version.

## The changelog

`CHANGELOG.md` is generated from the commit messages with [git-cliff](https://git-cliff.org) and `cliff.toml`, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format. Never edit it by hand; regenerate it:

```sh
git-cliff -o CHANGELOG.md
```

### How the commits are sorted

The changelog is for the people who use SlotPilot. How `cliff.toml` sorts the commits:

| Section | Commits |
| --- | --- |
| Added | `feat` |
| Changed | `perf`; a breaking change of any other type (`refactor!:`, `docs!:`, a `BREAKING CHANGE:` footer); anything that does not follow Conventional Commits |
| Removed | a breaking `feat` or `refactor` whose description starts with "remove", "drop" or "delete" |
| Fixed | `fix` |
| Security | a `fix` or `build` that names an advisory, a vulnerability, a CVE, a RUSTSEC id or security |
| (left out) | `docs`, `refactor`, `build`, `test`, `ci`, `chore`, `style` that are not breaking; merge commits |

A breaking change is never left out. How an entry looks:

- The scope is shown in bold.
- A breaking change is marked **BREAKING:** with the text of its `BREAKING CHANGE:` footer below it.
- `Co-authored-by` lines are dropped.

This is why commit descriptions are written for the people who read the changelog.

### The first release

The first release, 0.1.0, is the exception: its section is a summary of what SlotPilot does, grouped by area, with a link to the handbook, not the list of the commits before it.

- The summary is written in the template of `cliff.toml` (the branch for a version without a previous version), so `CHANGELOG.md` still comes from git-cliff alone.
- While there is no tag yet, **Unreleased** shows it.
- Change it there if a feature of the first release is renamed or dropped before the tag, and keep it true to the handbook.
- After the first release, point the handbook links in the issue forms (`.github/ISSUE_TEMPLATE/`) from `dev/` to `latest/`. Links to the site's root, as in the README, lead to `latest/` by themselves.

Every later version lists its commits.

### Tags and the coming version

Releases are the tags matching `v[0-9].*`.

Pre-release tags (`v1.3.0-rc.1`) get no section of their own once they exist (`ignore_tags` in `cliff.toml`):

- Their commits go into the next version, so the section of 1.3.0 lists everything since 1.2.0.
- A pre-release of 0.1.0 does not take the summary from it.

Until the tag exists, the new commits appear under **Unreleased**. To give them their version in the commit that goes into the release, name the coming tag with git-cliff's `--tag` option:

```sh
git-cliff --tag v0.2.0 -o CHANGELOG.md
git-cliff --tag v1.3.0-rc.1 -o CHANGELOG.md   # the same for a pre-release
```

`git-cliff --bump -o CHANGELOG.md` does the same with the version it suggests (above).

### The release notes

The release workflow publishes this section as the release notes, so it must be in the tagged commit: without it the release stops in its first job.

`packaging/release-notes.sh <version>` prints the notes the release will get, e.g. `packaging/release-notes.sh 0.2.0`.

The repository prescribes no commit message for the version bump and the changelog.

## Tagging

The tag starts the release. It must be `v` followed by exactly the workspace version, on a commit that has that version:

```sh
git tag v0.2.0
git push origin v0.2.0
```

The repository does not say whether the tag is annotated or signed, nor who may push one; anyone who can push tags to the repository can start a release.

Before tagging, you can build and try the packages of the commit without releasing: start the Packages workflow by hand (`workflow_dispatch`) on the branch; its run keeps the packages as artifacts `packages-<target>`.

## What the release workflow does

`.github/workflows/release.yml` runs on tags `v*` only:

1. **Check the version.** Nothing else runs when this fails.
   - It reads the first `version = "…"` from `Cargo.toml` and stops unless the tag is `v` plus that version.
   - It stops if `CHANGELOG.md` has no section for that version (`packaging/release-notes.sh`).
2. **CI and Packages, side by side.**
   - It calls `ci.yml`: formatting, lints, tests, the generated types, the handbook and its links, `cargo deny`, the minimum Rust version; see [testing.md](testing.md#what-ci-runs).
   - It calls `packages.yml`: builds the archives, packages and installers for every system with the pinned Rust and tries each; see [building.md](building.md).
3. **Publish the release**, only when both passed.
   - It downloads every `packages-*` artifact and writes `SHA256SUMS` over them with `sha256sum`.
   - It runs `gh release create` with all of them, the title "SlotPilot 0.2.0", `--verify-tag` and the release notes.
   - A tag with a `-` in it (`v1.3.0-rc.1`) becomes a pre-release, with its notes made the same way.
4. **Online docs.** It calls `pages.yml` once the release is out.
   - That builds the handbook and the API reference (Swagger UI with the tag's `schemas/openapi.json`) with `packaging/pages.sh`.
   - It publishes them on GitHub Pages as `v<major>.<minor>/` (a patch release replaces its minor version's folder) and as `latest/`.
   - A pre-release never becomes `latest/`, and `latest/` never goes back to an older version than the one there.
   - The root of the site leads to `latest/`. See [operations.md](operations.md#online-docs).

The release notes on GitHub are the version's section of `CHANGELOG.md` without its heading, cut out by `packaging/release-notes.sh` from the tagged commit (not GitHub's generated notes). Nothing in the repository says whether anyone edits them afterwards.

If CI or a package fails, nothing is published. The repository does not describe how to go on from there (fix and move the tag, or raise the version and tag again).

If only the docs failed, start the Pages workflow by hand on the tag (`workflow_dispatch`): it builds the tag's docs anew.

## Between releases

Three things keep running without a release:

- `pages.yml` publishes the docs of every push to `main` as `dev/`, with a notice on every page that it is the development version.
- `packages.yml` runs on pushes that change `packaging/`, the tray, `slotpilot-control`, the server's build script and third-party notices, the UI's icon or the packages and release workflows.
  - It also runs every Monday at 03:17 UTC on the default branch, so a change elsewhere (a dependency, the UI, the service) that breaks a package shows up before the next release.
  - That weekly run is skipped when the last successful run already built the same commit.
- Dependabot (`.github/dependabot.yml`) opens one pull request a month that raises all GitHub Actions together, with `ci:` commits.
  - Every action is pinned by its full commit SHA with the version as a comment (`uses: owner/action@<sha> # v1.2.3`).
  - Add a new action the same way, never by tag or branch.

## Raising the pinned tools

Dependabot raises only the actions. The tools are pinned to exact versions so that a release is built with what was tested before, and are raised by hand:

| Tool | Where | Notes |
| --- | --- | --- |
| Rust for the packages | `RUST_VERSION` in `.github/workflows/packages.yml` | Releases are built with it. `ci.yml` uses the latest stable and the minimum version, so problems with a new Rust show up there first. |
| Minimum Rust | `rust-version` in `Cargo.toml` | The `msrv` job of `ci.yml` reads it. Mention the new minimum where the docs name it. |
| Node | `NODE_VERSION` in `ci.yml` and `packages.yml` | Keep both the same. |
| pnpm | `packageManager` in `ui/package.json` | pnpm itself and `pnpm/action-setup` in the workflows follow it. |
| mdBook | `tool: mdbook@<version>` of `taiki-e/install-action` in `ci.yml`, `packages.yml` and `pages.yml` | See [mdBook](#mdbook) below. |
| lychee | `lycheeVersion` of `lycheeverse/lychee-action` in `ci.yml` and `pages.yml` | Keep both the same. |
| Container images | the digests in `packages.yml` (Debian, Ubuntu, Arch Linux) | See [Container images](#container-images) below. |
| Inno Setup, AppImage runtime | `packaging/windows/build.sh`, `packaging/appimage/build.sh` | A version and SHA-256 each, downloaded by `packaging/fetch.sh`. The AppImage runtime's licence file is renewed with it. |

### mdBook

- The action's manifest at its pinned commit holds the SHA-256 of each release archive.
- Raise it only together with the licences of the files it copies into the book: `crates/slotpilot-server/third-party/mdbook/` (`packages.json`, the entry `mdbook`; its README says where each file comes from).
- `packaging/check-mdbook.sh` stops every build with another version.
- The docs name the version too (README, CONTRIBUTING, CLAUDE.md and the pages in this folder).

### Container images

- Pinned by the digest of the multi-architecture index; raise with the digest the registry gives the tag then.
- The Arch image goes with the day in `packaging/test/arch.sh` (its packages come from the Arch archive of that day), and that day decides the `mdbook` the Arch build gets.

### After raising a tool

After raising one, let the workflows that use it run (push to a branch; start the Packages workflow by hand if no path it watches changed) before the next release.
