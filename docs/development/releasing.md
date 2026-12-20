# Releasing

How a version of SlotPilot gets out: choosing the version number, raising it, the changelog, the tag, what the workflows do after it, and what to do when a release fails.

Most of it is automated:

1. A person picks the version, raises it, regenerates the changelog and pushes a tag.
2. GitHub Actions tests, builds, publishes with the changelog's section as the release notes and puts the docs online.

The pieces live in the root `Cargo.toml` (the version), `cliff.toml` and `CHANGELOG.md` (the changelog), `packaging/release-notes.sh` and `packaging/version.sh`, and the workflows `.github/workflows/release.yml`, `ci.yml` (with its checks in `checks.yml`), `packages.yml` and `pages.yml`.

- [Version numbers](#version-numbers)
- [Raising the version](#raising-the-version)
- [The changelog](#the-changelog)
- [Tagging](#tagging)
- [What the release workflow does](#what-the-release-workflow-does)
- [When a release fails](#when-a-release-fails)
- [Between releases](#between-releases)
- [Raising the pinned tools](#raising-the-pinned-tools)

The first release, 0.1.0, came out on 2026-12-17 (tag `v0.1.0`), the second, 0.2.0, on 2026-12-20 (tag `v0.2.0`). The workspace version stays 0.2.0 until the next release is chosen; builds in between are development versions ([Pre-releases and development versions](#pre-releases-and-development-versions)). The section of 0.1.0 in the changelog is a short summary instead of the list of commits ([The first release](#the-first-release)); that of 0.2.0 has a summary above its list ([Summaries of later versions](#summaries-of-later-versions)).

## Version numbers

Versions follow [SemVer 2.0.0](https://semver.org/): `MAJOR.MINOR.PATCH`. Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/) (see [CONTRIBUTING.md](../../CONTRIBUTING.md#commits)), and their types decide the next version:

| Commits since the last release | Next version from 1.0.0 on | Before 1.0.0 |
|---|---|---|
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

Builds of anything but the tagged commit get a development version from `packaging/version.sh`, with the commit's time (UTC) and short hash, e.g. `0.1.1-dev.202612141830.0123abc` in file names and `0.1.1~dev202612141830.0123abc` for Debian. Its Debian and Arch versions sort after the release before it and before the release it leads to, so a newer trial build replaces an older release and the next release replaces the trial:

- While the workspace version has no tag yet, the build leads to it: `0.2.0-dev.<time>.<commit>` sorts before 0.2.0.
- Once the tag exists and the commit comes after it, the build leads to the next patch: after 0.1.0, `0.1.1-dev.<time>.<commit>` sorts after 0.1.0 and before 0.1.1 and 0.2.0. So the version in `Cargo.toml` stays until the next release is chosen.
- After a pre-release, the build gets one more identifier: after `1.3.0-rc.1`, `1.3.0-rc.1.dev.<time>.<commit>` (Debian `1.3.0~rc.1.dev…`) sorts after it and before `1.3.0-rc.2` and 1.3.0.
- One case sorts wrong: once a pre-release's version is raised to the release (`1.3.0-rc.2` to `1.3.0`), its builds (`1.3.0-dev…`) sort before the pre-release until the tag exists. Tag the release soon after raising it.
- The plain number for Windows and macOS stays the workspace version, the one the programs report.
- Telling whether the version is released needs the tag and the history back to it. A shallow clone words every build as before the release and warns; the workflows that build packages fetch the whole history.

`packaging/test/version.sh` tries all of these in throwaway repositories. See [building.md](building.md).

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
git diff --stat   # Cargo.toml, Cargo.lock, schemas/openapi.json, perhaps ui/src/lib/api-types.ts, ui/package.json
```

`ui/package.json` has a `version` field too. Nothing in the build reads it, but it follows the workspace version: raise it by hand in the same commit, to the same version.

## The changelog

`CHANGELOG.md` is generated from the commit messages with [git-cliff](https://git-cliff.org) and `cliff.toml`, in the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format. Never edit it by hand; regenerate it:

```sh
git-cliff -o CHANGELOG.md
```

### How the commits are sorted

The changelog is for the people who use SlotPilot. How `cliff.toml` sorts the commits:

| Section | Commits |
|---|---|
| Added | `feat` |
| Changed | `perf`; a breaking change of any other type (`refactor!:`, `docs!:`, a `BREAKING CHANGE:` footer); anything that does not follow Conventional Commits |
| Removed | a breaking `feat` or `refactor` whose description starts with "remove", "drop" or "delete" |
| Fixed | `fix` |
| Security | a `fix` or `build` that names an advisory, a vulnerability, a CVE, a RUSTSEC id or security |
| (left out) | `docs`, `refactor`, `build`, `test`, `ci`, `chore`, `style` that are not breaking; merge commits |

A breaking change is never left out. How an entry looks:

- The scope is shown in bold.
- A breaking change is marked **BREAKING:** with the text of its `BREAKING CHANGE:` footer below it: the footer's first paragraph, on one line.
  - git-cliff's parser takes a line that begins with anything and a colon for a new footer, so a footer's next line that begins with `` `{"error": `` or `https://` would end the footer there. A `commit_preprocessors` entry joins such a line to the line before it.
  - A real footer, a token of letters, digits and `-` followed by `: ` or ` #` (`Refs: …`), still starts a new footer.
- `Co-authored-by` lines are dropped.
- The placeholder `<package>/<part>` of an older breaking change is put into backticks by another `commit_preprocessors` entry, since Markdown would drop it as HTML tags. Write such placeholders in backticks in the commit message.

This is why commit descriptions are written for the people who read the changelog.

### The first release

The first release, 0.1.0, is the exception: its section is a summary of what SlotPilot did then, grouped by area, with a link to the handbook, not the list of the commits before it.

- The summary is written in the template of `cliff.toml` (the branch for a version without a previous version), so `CHANGELOG.md` still comes from git-cliff alone.
- It describes 0.1.0 as released: leave it as it is. What came after it is listed by its commits under the next version.

The handbook links in the issue forms (`.github/ISSUE_TEMPLATE/`) and the README's links to handbook pages point to `latest/`, the handbook of the newest release:

- Links to the site's root, as in the README, lead to `latest/` by themselves.
- A link to a page that is new since the last release points to `dev/` until the release that brings the page, and is switched to `latest/` with it (0.2.0 did so for Theme format, Layout format, Plugin format and Writing plugins).
- The README's other links into the docs are absolute GitHub URLs too, because the README ships in the packages, where relative links lead nowhere.

### Summaries of later versions

Every later version lists its commits. A version may also get a short summary above them, as 0.2.0 has:

- It is written in the template of `cliff.toml`, in the branch `{% if version == "v0.2.0" %}` below the comment "Summaries"; another version gets a branch `{% elif version == "vX.Y.Z" %}` beside it.
- Its commits then come under the heading **All changes**, with their sections (Added, Changed …) one level lower.
- The branch names the tag, so the summary shows with `git-cliff --tag v0.2.0` or once the tag exists, never under **Unreleased**.
- Write it before tagging, from the commits since the last release and the handbook, for the people who use SlotPilot: short points grouped by area, and what breaks under "Upgrading from …", in the words of the handbook's [updates page](../user/src/operations/updates.md).
- Once released, leave it as it is, like the summary of 0.1.0.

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
   - It calls `ci.yml`: formatting, lints, tests, the generated types, the handbook and its links, `cargo deny`, the minimum Rust version, the code for macOS compiled on Linux; see [testing.md](testing.md#what-ci-runs).
   - It calls `packages.yml`: builds the archives, packages and installers for Linux and Windows with the pinned Rust and tries each; see [building.md](building.md). A release has nothing for macOS: people build it themselves (the handbook's [macOS page](../user/src/operations/installation/macos.md)).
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

If CI or a package fails, nothing is published. What to do when a job fails is in [When a release fails](#when-a-release-fails).

## When a release fails

What to do when the release workflow stops part of the way. This is worked out from `release.yml`, `packages.yml`, `pages.yml` and `packaging/pages.sh`; none of it has been tried on a real release yet.

`vX.Y.Z` stands for the tag of the release, `<run-id>` for its run of the Release workflow:

```sh
gh run list --workflow release.yml --limit 5   # the runs, with their ids
gh run view <run-id>                           # which job failed
```

### What is out at each stage

| Failed job | Public by then | What to do |
|---|---|---|
| Check the version | the tag | [Tag again](#tagging-again): on the right commit, or after adding the version or its changelog section. |
| CI or Packages | the tag | A passing fault (a download, a runner, a flaky test): [run the failed jobs again](#running-failed-jobs-again). A fault in the tagged commit: [tag again](#tagging-again). |
| Publish release | the tag, perhaps a draft release with some of the files | Delete a draft that was left, then run the failed jobs again. |
| Online docs | the tag and the published release with all its files | Run the failed jobs again, or the Pages workflow by hand; see [The docs](#the-docs). |

A fault found in the release itself after it is out (a package that does not start, wrong notes) is fixed by a new release: [raise the PATCH version](#raising-the-patch-version-instead).

How the stages behave:

- **Check the version, CI and Packages** publish nothing. When one of them fails, the publishing job and the docs do not run.
- **Publish release** writes `SHA256SUMS` and runs `gh release create`. With files to attach, `gh` makes a draft release, uploads the files one by one and publishes it only at the end. These are separate requests, not one step: when it fails half-way, a draft with part of the files may be left. Drafts are seen only by people with write access to the repository.
- **Online docs** publish `vX.Y/` and `latest/` in one push to `gh-pages`. When the build, its link check or the push fails, neither folder changes.

### Running failed jobs again

```sh
gh run rerun <run-id> --failed
```

This runs the failed jobs again and the jobs after them, with the same commit and the workflow files of the tag. It helps when the fault was passing; a fault in the tagged commit fails the same way again.

A job that GitHub cancelled because no runner was free ("The job was not acquired by Runner") is such a passing fault: run it again later.

Before running **Publish release** again, look for a draft left from the failed attempt and delete it, so that `gh release create` starts afresh:

```sh
gh release list                      # a draft shows as "Draft"
gh release delete vX.Y.Z --yes       # deletes the release only; the tag stays
```

### Tagging again

As long as no release was published, the tag is the only thing out. Delete it, fix the commit and tag again:

```sh
gh release delete vX.Y.Z --yes       # only if a draft was left
git push origin --delete vX.Y.Z      # the tag on GitHub
git tag -d vX.Y.Z                    # the tag here
```

Then fix the fault on `main` and give the version's changelog section the new commits, without the old tag, so they go into it:

```sh
git-cliff --tag vX.Y.Z -o CHANGELOG.md
```

Commit, push and tag the new commit as in [Tagging](#tagging); the new tag starts a new run. Anyone who fetched the old tag keeps it until they fetch with `git fetch --tags --force`.

### Raising the PATCH version instead

Do not tag a version again once its release was published: people may have downloaded it, and the same version with other contents does harm.

- Debian and Arch Linux see the same version as installed already, so an upgrade would not replace the broken package.
- The files and their `SHA256SUMS` would change under the same names.
- Its docs are out in `vX.Y/` and `latest/`.
- If immutable releases are switched on for the repository (a setting on GitHub, not in the repository's files), a published release's tag and files cannot be changed or deleted at all.

Instead, fix the fault on `main` and release the next PATCH version (`vX.Y.Z+1`): [raise the version](#raising-the-version), regenerate the changelog with `--tag vX.Y.Z+1` and tag it. For a pre-release, release the next one instead (`v1.3.0-rc.2` after `v1.3.0-rc.1`).

Keep the broken release's tag: git-cliff needs it for the version's changelog section, else its commits move into the next version. The repository does not say what happens to the broken release itself. A note in its notes (`gh release edit vX.Y.Z --notes-file <file>`) or deleting the release but not the tag (`gh release delete vX.Y.Z --yes`) both keep the tag.

### The docs

When only **Online docs** failed, the release is out and the docs on GitHub Pages are those of before. Run the failed jobs again, or start the Pages workflow by hand on the tag (`workflow_dispatch`), which builds the tag's docs anew:

```sh
gh workflow run pages.yml --ref vX.Y.Z
```

Both use the tag's own `pages.yml`, `packaging/pages.sh` and docs. If the fault is in one of them, they fail again; the docs then come with the next PATCH release.

What the folders do (`packaging/pages.sh install`):

- `latest/` never goes back. A version older than the one in `latest/version.txt` leaves `latest/` alone, so docs of a broken release stay in `latest/` until a newer release replaces them. The same version replaces it.
- `vX.Y/` is replaced by whichever release of that minor version publishes last, an older one too. Do not start the Pages workflow by hand on an older tag of a minor version that has a newer release.
- `dev/` is not touched by a release.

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
|---|---|---|
| Rust for the packages | `RUST_VERSION` in `.github/workflows/packages.yml` | Releases are built with it. The checks (`checks.yml`) use the latest stable and `ci.yml`'s `msrv` job the minimum version, so problems with a new Rust show up there first. |
| Minimum Rust | `rust-version` in `Cargo.toml` | The `msrv` job of `ci.yml` reads it. Mention the new minimum where the docs name it. |
| Node | `NODE_VERSION` in `checks.yml` and `packages.yml` | Keep both the same. |
| pnpm | `packageManager` in `ui/package.json` | pnpm itself and `pnpm/action-setup` in the workflows follow it. |
| mdBook | `tool: mdbook@<version>` of `taiki-e/install-action` in `ci.yml`, `packages.yml` and `pages.yml` | See [mdBook](#mdbook) below. |
| lychee | `lycheeVersion` of `lycheeverse/lychee-action` in `ci.yml` and `pages.yml` | Keep both the same. |
| cargo-deny | `tool: cargo-deny@<version>` of `taiki-e/install-action` in `ci.yml` | The release archive, checked by the SHA-256 in the action's manifest; the version must be in the manifest at the action's pinned commit. Mention the new version where the docs name it. |
| cargo-machete | `tool: cargo-machete@<version>` of `taiki-e/install-action` in `ci.yml` | As cargo-deny: the version must be in the action's manifest at its pinned commit. Mention the new version where the docs name it. |
| Runner images | `runs-on` and the matrices' `os` in `ci.yml`, `packages.yml`, `pages.yml` and `release.yml` | See [Runner images](#runner-images) below. |
| Container images | the digests in `packages.yml` (Debian, Ubuntu, Arch Linux) | See [Container images](#container-images) below. |
| Inno Setup, AppImage runtime | `packaging/windows/build.sh`, `packaging/appimage/build.sh` | A version and SHA-256 each, downloaded by `packaging/fetch.sh`. The AppImage runtime's licence file is renewed with it. |

### mdBook

- The action's manifest at its pinned commit holds the SHA-256 of each release archive.
- Raise it only together with the licences of the files it copies into the book: `crates/slotpilot-server/third-party/mdbook/` (`packages.json`, the entry `mdbook`; its README says where each file comes from).
- `packaging/check-mdbook.sh` stops every build with another version.
- The docs name the version too (CONTRIBUTING, CLAUDE.md and the pages in this folder).

### Runner images

Every job names its runner by the image version, never by a `-latest` label, so a new image comes with a change here and not on its own. Today:

- Linux: `ubuntu-24.04` and `ubuntu-24.04-arm`; the Linux packages are built on `ubuntu-22.04` and `ubuntu-22.04-arm` for the older glibc (see `packages.yml`).
- Windows x86_64: `windows-2025`.

No job runs on macOS; the code for macOS is compiled on Linux (`ci.yml`'s `macos` job, see [testing.md](testing.md#what-ci-runs)).

To raise one, change the label in every workflow that names it, in the list above and in [testing.md](testing.md#what-ci-runs). The labels GitHub offers, and which image each `-latest` label points to, are in the README of [actions/runner-images](https://github.com/actions/runner-images#available-images). A job's log names the image it ran on, under "Set up job", "Runner Image".

### Container images

- Pinned by the digest of the multi-architecture index; raise with the digest the registry gives the tag then.
- The Arch image goes with the day in `packaging/test/arch.sh` (its packages come from the Arch archive of that day), and that day decides the `mdbook` the Arch build gets.

### After raising a tool

After raising one, let the workflows that use it run (push to a branch; start the Packages workflow by hand if no path it watches changed) before the next release.
