# Releasing

How a version of SlotPilot gets out: choosing the version number, raising it, the changelog, the check before a release, the tag, what the workflows do after it, and what to do when a release fails.

Most of it is automated:

1. A person runs the check before a release, picks the version, raises it, regenerates the changelog and pushes a tag.
2. GitHub Actions tests, builds, publishes with the changelog's section as the release notes and puts the docs online.

The pieces live in the root `Cargo.toml` (the version), `cliff.toml` and `CHANGELOG.md` (the changelog), `packaging/release-notes.sh` and `packaging/version.sh`, and the workflows `.github/workflows/release.yml`, `ci.yml` (with its checks in `checks.yml`), `packages.yml` and `pages.yml`.

- [Version numbers](#version-numbers)
- [Raising the version](#raising-the-version)
- [The changelog](#the-changelog)
- [Before a release: the check](#before-a-release-the-check)
- [Tagging](#tagging)
- [What the release workflow does](#what-the-release-workflow-does)
- [When a release fails](#when-a-release-fails)
- [Between releases](#between-releases)
- [Raising the pinned tools](#raising-the-pinned-tools)

The first release, 0.1.0, came out on 2026-12-17 (tag `v0.1.0`), the second, 0.2.0, on 2026-12-20 (tag `v0.2.0`), the third, 0.3.0, on 2026-12-25 (tag `v0.3.0`), the fourth, 0.4.0, on 2026-12-30 (tag `v0.4.0`). The workspace version stays 0.4.0 until the next release is chosen; builds in between are development versions ([Pre-releases and development versions](#pre-releases-and-development-versions)). The section of 0.1.0 in the changelog is a short summary instead of the list of commits ([The first release](#the-first-release)); those of 0.2.0, 0.3.0 and 0.4.0 have a summary above their lists ([Summaries of later versions](#summaries-of-later-versions)).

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

The links to handbook pages in the issue forms (`.github/ISSUE_TEMPLATE/`), the README and `docs/API.md` point to `latest/`, the handbook of the newest release, and so does the one to the API reference in `docs/API.md`:

- Links to the site's root, as in the README, lead to `latest/` by themselves.
- A link to a page that is new since the last release points to `dev/` until the release that brings the page, and is switched to `latest/` with it (0.2.0 did so for Theme format, Layout format, Plugin format and Writing plugins).
- The README's other links into the docs are absolute GitHub URLs too, because the README ships in the packages, where relative links lead nowhere.

### Summaries of later versions

Every later version lists its commits. A version may also get a short summary above them, as 0.2.0, 0.3.0 and 0.4.0 have:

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

## Before a release: the check

Before every release a fixed check runs on the commit to be released, before the version is raised and the changelog written. It has twelve steps.

- **It only reports.** It changes nothing in the repository, and writes into a folder outside it.
- **The changes since the last release get the closest look:** the last tag is `git describe --tags --abbrev=0`, and the changes are `git diff <tag>..HEAD` and `git log <tag>..HEAD`.
- **Every finding is verified** before it goes into the report: with the file and line, or the command that shows it, and a severity.
- **After the check** the findings are gone through, and those chosen are fixed in commits of their own. The steps they touch run again. Then comes [Raising the version](#raising-the-version), [the changelog](#the-changelog) and [Tagging](#tagging).

A finding of **high** severity blocks the release:

- data lost or wrong, or a wrong race result;
- a way for someone without the role to change data or stop a race;
- a handbook instruction that fails;
- a breaking change not marked as one;
- a failed update test or series test.

Others are fixed before the release or noted for later.

The steps can be run by hand as below, or all together with Claude Code ([The check with Claude Code](#the-check-with-claude-code)). `<out>` stands for the folder outside the repository, `<tag>` for the last release.

### The twelve steps

1. **Code review** of the areas changed since `<tag>`: correctness bugs, read with their callers and tests and each one checked. Look for cases left out (no driver on a lane, teams, heats, a pause, a crash mid-run), threads racing, errors that lose data, and what an update does to an installed version's files and database. The file of each area in this folder comes first.
2. **Security review** of the same areas:
   - roles and rights: the role each route and command needs, and what API tokens can do;
   - logins and sessions;
   - plugins: their approval, and what their code can reach;
   - uploads and imports: limits, paths in archives, and a body read before the role is checked;
   - the network: CORS, the origin check, the WebSocket, and what answers without a login.
3. **Docs review** of the handbook (`docs/user/`), this folder, `docs/API.md`, the README and `CONTRIBUTING.md`:
   - correct: commands, settings, defaults and limits exist as written;
   - complete: every change is described where [CLAUDE.md](../../CLAUDE.md) says;
   - consistent: the README and the handbook's introduction agree with the topic pages, and the glossary's terms are used.

   Also `mdbook build docs/user` and lychee ([testing.md](testing.md#the-docs-mdbook-and-lychee)), and a list of handbook pictures that may be out of date. Retaking them with `pnpm screenshots` ([building.md](building.md#screenshots)) comes after the check.
4. **Docs against behaviour.** For each group of handbook chapters, its claims are checked against the code and the tests. For the chapters changed since `<tag>`, the claims about the UI are also tried in the running app: a debug service with a scratch `SLOTPILOT_DATA_DIR` on a free port, the simulator, and a browser driven by Playwright. Missing features are findings both ways: described but not there, and there but not described.
5. **Update test:** an installation of `<tag>` updated to this commit, with `pnpm update-test` ([below](#the-update-test)). Blocks the release if any step fails. What the older version can no longer read after the update is a note for the release report only: the handbook and the summary describe updates, not the way back.

   If anything changed since `<tag>` that a series is made of (series, race days, results, drivers, cars, teams, profiles or [the package of a series](series-package.md)), also `pnpm series-test` ([below](#the-series-test)). It blocks the release too if any step fails.
6. **Dependencies and licences:**
   - `cargo deny --all-features check advisories licenses`, as CI runs it;
   - in `ui/`, `pnpm audit --prod` for what ships and `pnpm audit` for the tools;
   - the third-party notices ([building.md](building.md#third-party-licences)), and new dependencies since `<tag>` (`git diff <tag>..HEAD -- Cargo.lock ui/pnpm-lock.yaml`);
   - the pinned tools of [Raising the pinned tools](#raising-the-pinned-tools): is a newer version out?

   An advisory that reaches SlotPilot, or a licence not allowed, blocks the release.
7. **Interface diff** since `<tag>`: `git diff <tag>..HEAD -- schemas/ ui/public/slotpilot-plugin.d.ts`, the OpenAPI file, the type file for plugins, the JSON Schemas and the limits file.
   - A field, path or error code removed or changed, a value refused that was accepted, or a limit lowered breaks other programs, plugins or the files of an installed version.
   - Each such change needs a commit marked `!` with a `BREAKING CHANGE:` footer, so the changelog shows it, and `docs/API.md` must describe it.
8. **Picture comparison** of the race views and the certificate designs ([building.md](building.md#comparing-the-race-views)): `pnpm viewshots` of `<tag>`, twice, in a worktree of it, then of this commit, then `pnpm viewshots compare <out>/a1 <out>/a2 <out>/b <out>/diff`. Every difference must be meant by a commit since `<tag>`.
9. **Rule check** of [CLAUDE.md](../../CLAUDE.md)'s rules, with `pnpm rule-check` ([below](#the-rule-check)):
   - no requirement IDs and no private paths, in the tracked files, the commit messages since `<tag>` and the changelog's coming section;
   - the UI texts of changed components in the catalogues.

   A certain finding blocks the release.
10. **Untested list:** what is new since `<tag>` and was tried only with fakes, the simulator or tests, not on a real track. It comes from the commits, from CLAUDE.md's list of what was tried, and from the maintainer's local task notes. It goes into the release notes and into the next test at the track; it does not block.
11. **Soak run:** a race of 20 minutes on the simulator, with `pnpm soak` ([below](#the-soak-run)). It measures memory, the size of the database and its journal, and how long a pass takes to show, and restarts the service in the middle of the race. Laps lost, no offer to continue the race, or no result block the release; memory growth is judged.
12. **Changelog summary:** a draft of the version's summary for `cliff.toml`'s template ([Summaries of later versions](#summaries-of-later-versions)), from the commits and the handbook. The README's highlights and the handbook's introduction are checked against it. The draft goes into the report; it is committed with the version, not by the check.

### The update test

`pnpm update-test` (`ui/scripts/update-test.ts`) is step 5 as a script:

```sh
cd ui
pnpm update-test <out>/update-test                 # from the last tag
pnpm update-test <out>/update-test --previous v0.2.0 --backup <real backup>.zip
```

1. It checks `<tag>` out into a worktree in the output folder and builds its service there, into a target folder of its own. It also builds this commit's service. Either may be given built already, and the worktree made already: `--previous-src`, `--previous-binary` and `--current-binary`.
2. It fills the older version over its HTTP API:
   - users, an API token, drivers and cars with photos, a team;
   - a track profile with a logo, race profiles with fuel, tires and rain;
   - profiles whose format changed since: a track profile for each device kind renamed after 0.2.0, under its old name, and a race profile with rain at random on a grid but no tire wear;
   - a practice, a race evening with a race;
   - a series with rounds with and without a name, an evening whose race in heats counts for one of them, with more drivers than lanes and the metre lap, and an evening under way;
   - a preset, a theme, a layout, a certificate design, the example plugin approved, and changed backup settings.

   Then it copies the data for step 5 and downloads a backup. Last, it starts a race on the simulator and kills the service mid-race, so the journal holds a run interrupted by a crash.
3. It starts this commit's service on a copy of that data folder and checks:
   - it starts, and backs up before bringing the database up to date if migrations are pending;
   - every list holds what it held, and every profile reads;
   - the renamed device kinds have their new names and their settings, and the rain without tire wear stayed so, now by average times;
   - it offers the interrupted race, continues it with its laps, and saves its result;
   - restoring the old backup gives back what it held.

   Fields of items that are gone or changed are noted, to be looked at: a format may have moved a field.
4. It updates four small installations with the speech settings that versions up to 0.3.0 had, one for each choice of who speaks (automatic, service, browser, off). Each has a Piper voice chosen for one language, one that is gone by the time of the update for another, and eSpeak NG for a third. The table made of them must fit, also after it is saved, and the other speech settings must be kept. Files that are never run stand in for Piper, eSpeak NG and the voices. From a version that has the table already, this step is left out with a note.
5. It starts this version on the data copied before the interrupted race and checks the race days: the table of each series says what it said, each round is one evening with the same name, everyone of the race in heats is in the one list of drivers, and the evening under way goes on to its end and counts for its series.
6. `--backup` restores a real backup in this version too, on a fresh data folder. It then logs in with a password set by `reset-password` on that copy, and lists what the backup holds.
7. The way back, as notes: the older version started on the updated data folder, what it reads of speech settings saved by this version, and two backups restored in the older one, each in a fresh data folder: one of this version, and the one made before the update. Whatever goes wrong there is a note too and never fails the test. The notes are for the release report and do not go into the handbook.

It writes `update-test.md` and `update-test.json` and keeps the data folders. It stops every service it started and removes the worktree it made. It ends with code 1 if a step failed. It changes nothing in the repository; the data stays in the output folder.

### The series test

`pnpm series-test` (`ui/scripts/series-test.ts`) belongs to step 5: a race series goes round three installations as [packages](series-package.md), over real services.

```sh
cd ui
pnpm series-test
pnpm series-test --keep     # keep the data folders and the packages, and say where
```

It builds this commit's service (`SLOTPILOT_SERVER_BINARY` may name one built already), runs a copy of it, and starts it for three clubs, A, B and C. Each has a data folder, a free port, a track of its own with other lanes, colours and logo, and its own drivers. Everything goes over the HTTP API, as race control's browser does it. The races run on the simulator with laps of a fifth of a second and without start lights, so all of it takes about a minute.

1. **A** makes a series with four race days, one without a track and one without a date, regular drivers with photo, melody, birth date and cars, and a plan of practice, qualifying in groups and a race in heats by a race profile of its own. It drives the first day and exports.
2. **B** has one of the drivers by the same name, one spelled otherwise and a namesake born in another year. It matches them and imports. It must then have the series, the table and the results as A has them, with A's track, lane colours and logo; its records stay, its statistics count the new laps. It drives the second day with a guest who signed up, corrects a heat, whose overall result follows, and exports.
3. **C**, new to all of it, imports B's package, drives the third day and exports.
4. **A** has meanwhile moved the last day, changed a driver and given a penalty in a heat, which changes the overall result and the table too. It imports C's package: its own results stay its own and are not there twice, the other days appear. Only the two drivers changed at both A and B are conflicts, with the later change preselected. Each answer is tried on a copy of A's data.
5. **A corrects a heat B drove and exports, B and C import**, without a question. The series is then the same on all three, as anyone sees it and in the packages they export (`sameForm`: without what may differ, such as which UUID an item has as its own). Each overall result is that of its heats.
6. **On copies of the data:**
   - older packages that come late, and one that comes twice, change nothing;
   - two packages that cross bring both changes. Each club changed another heat of one race: nobody is asked, the overall result is that of the heats with both changes, and the next packages have nothing new for either;
   - B deletes the race A drove: it goes on counting at A and nobody is asked, however often the packages go back and forth. B deletes one it drove itself, and it goes at A too;
   - a race day left out comes with the next import;
   - export, preview and import are refused while a race day of the series is under way, and the import once anything changed since the preview;
   - the service is killed (SIGKILL) twelve times in the middle of an import, of a new series and of one there already. After the restart all of it is there or nothing, all of it if the import was answered, and the next import brings all.
7. **On copies too:** a team renamed in a series of teams, a driver deleted at B but still in A's package, and drivers imported from a file in between. Also:
   - a match taken back at B is asked about by every package after it. Answered as the same after all, everything is as before. Answered as somebody new, what B drove stays with its own driver, also a heat A corrected since, and all that came from elsewhere is the new one's; back at A, what A drove still names whom it named;
   - a race profile changed at A, then at both: neither club takes the other's, and the preview says so (`own_profile`). A day B drives by its own comes to A with the rules it was driven by, and the plans still name the profile;
   - a series closed at A while B drives, corrects and plans a day: A takes all of it and the series stays closed, B then closes it too, and a club new to it gets it closed. Opened again at B and changed at A it is a conflict.

Every step prints a line with its checks and its time, and what was not as it should be. The exit code is 1 if a step failed. The steps after a failed one still run; those that need what it made fail in their turn. The data folders are in the system's temporary folder and go at the end, unless `--keep` is given.

The moments of the kills start from the time one import took and move towards the one where `nothing` turns to `all`, so they fall elsewhere in each run. The line of the step says how each of them ended.

### The rule check

`pnpm rule-check` (`ui/scripts/rule-check.ts`) is step 9 as a script:

```sh
cd ui
pnpm rule-check [--since <tag>] [--notes <notes folder>] [--private <path>] [--json <out>/rule-check.json]
```

It looks in every tracked file, in the commit messages since the tag (`--since`, the last tag unless given) and in the coming section of the changelog (`git-cliff --unreleased`):

- **Requirement IDs:** those named by the files of the notes folder (such as `tasks/XQ-12.md`) are certain findings. Tokens shaped like one (`XQ-12`, without UTF-8, SHA-256, licence names and versions) are for a person to judge. The number that begins an OSRP line (`E1 IN 4 L 1734550`, `R7 OK`) is none, even where a note is called so.
- **Private paths:** the notes folder, the paths given with `--private` and the home folder, each also as written from the repository (`../<folder>`). They come from the arguments, never from the script. `CLAUDE.md` names the private folder in its rules and is left out of this part.
- **UI texts:** text written out in the markup of the `.svelte` files changed since the tag, not taken from the catalogues, for a person to judge. The catalogues themselves are held to each other by `pnpm check`.

It prints the findings as Markdown and ends with code 1 if a finding is certain.

### The soak run

`pnpm soak` (`ui/scripts/soak.ts`) is step 11 as a script:

```sh
cd ui
pnpm soak <out>/soak                 # before a release: 20 minutes
pnpm soak <out>/soak --minutes 5     # a trial of the script
```

It starts this commit's service with a data folder in the output folder (`SLOTPILOT_SERVER_BINARY` may name one built already) and drives a time race of four cars on the simulator:

- with fuel, tire wear and random rain;
- each car stands at start/finish to refuel every 20 laps;
- race control calls rain and dry, presses chaos once (every 15 minutes in a race of half an hour or more), and resumes;
- halfway the service is killed (`--restart stop` stops it instead), started again on the same data folder, and the race continued.

Every 30 seconds (`--sample-s`) it measures the service's memory, the database with its WAL, and the entries of the journal. For every pass it measures how long until a snapshot shows its lap. It writes `soak.md` and `soak.json`, and ends with code 1 if laps were lost, the race was not offered after the restart, or no result was saved.

The scripts share the service helpers of the picture scripts (`ui/scripts/service.ts`) and the race on the simulator (`ui/scripts/race.ts`, with `pnpm screenshots`). What can be tested without a service, their arguments, comparisons, numbers and reports, is in `update-test-lib.ts`, `series-test-lib.ts`, `rule-check-lib.ts` and `soak-lib.ts`, each with a Vitest test beside it.

### The check with Claude Code

The repository holds a Claude Code workflow for the check, `.claude/workflows/release-check.js`. It runs the twelve steps with nine agents and writes a report in the language asked for, with the pictures beside it. Start it in Claude Code by asking to run the saved workflow `release-check`, with the output folder as an argument:

```json
{ "out": "/absolute/folder/outside/the/repository" }
```

Further arguments, all optional:

| Argument | Meaning |
|---|---|
| `previous` | the release to compare with and update from, e.g. `"v0.2.0"`; the last tag if missing |
| `notes` | the maintainer's local task notes, read only: requirement IDs for the rule check, and what was tested how for the untested list |
| `backup` | a real backup file for the update test |
| `soakMinutes` | the length of the soak run; 20 if missing, as before a release |
| `language` | the report's language; German if missing |

How the steps are shared out:

| Agent | Steps | Runs |
|---|---|---|
| Build, dependencies | 6, and the builds the others use | first |
| Code and security review | 1, 2 | first |
| Docs review, rule check | 3, 9 | first |
| Interfaces, untested, changelog | 7, 10, 12 | first |
| Docs against behaviour | 4 | after the builds |
| Update test, series test | 5; the series test only if the condition there holds, else the report says why not | after the builds |
| Picture comparison | 8 | after the builds |
| Soak run | 11 | after the builds |
| Verify and report | tries to refute every finding, writes the report, removes the worktree and builds of the older version | last |

The builds go into `<out>/work`:

- the UI and this commit's service, built once for all agents;
- the older version in a worktree with a target folder of its own, never the repository's `target/`.

Each agent starts its services with a scratch data folder on a free port and stops them again. None changes a tracked file.

A run takes about as long as the soak run plus an hour or two. Most of its cost is the reviews, the docs checked against the app, and the verification.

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
| Inno Setup, AppImage runtime | `packaging/windows/build.sh`, `packaging/appimage/build.sh` | A version and SHA-256 each, downloaded by `packaging/fetch.sh`. Inno Setup's release also has the SHA-256 in the `.issig` file beside the program (take `-x64.exe`); check in its revision history what changes for existing installations. The AppImage runtime's licence file is renewed with it. |
| Swagger UI | `crates/slotpilot-server/third-party/swagger-ui/` | The release archive and the notices of the libraries in it, for the service and the online API reference; its [README](../../crates/slotpilot-server/third-party/swagger-ui/README.md) says how. |
| Zig | `packaging/macos/lint.sh` | The C compiler of `ci.yml`'s `macos` job: `ZIG_VERSION` and `ZIG_SHA256` (from Zig's [download index](https://ziglang.org/download/index.json)), downloaded by `packaging/fetch.sh`. Mention the new version in [testing.md](testing.md#what-ci-runs). |

### mdBook

- The action's manifest at its pinned commit holds the SHA-256 of each release archive.
- Raise it only together with the licences of the files it copies into the book: `crates/slotpilot-server/third-party/mdbook/` (`packages.json`, the entry `mdbook`; its README says where each file comes from).
- `packaging/check-mdbook.sh` stops every build with another version.
- The docs name the version too (CONTRIBUTING, CLAUDE.md and the pages in this folder).

### Runner images

Every job names its runner by the image version, never by a `-latest` label, so a new image comes with a change here and not on its own. Today:

- Linux: `ubuntu-26.04` and `ubuntu-26.04-arm`; the Linux packages are built on `ubuntu-22.04` and `ubuntu-22.04-arm` for the older glibc (see `packages.yml`), and the AppImage and the systemd service are tried on `ubuntu-22.04` and `ubuntu-24.04` too. GitHub removes the 22.04 images on 17 April 2027 ([announcement](https://github.com/actions/runner-images/issues/14254)); before that, the Linux packages need another way to an older glibc, such as a container.
- Windows x86_64: `windows-2025`.

No job runs on macOS; the code for macOS is compiled on Linux (`ci.yml`'s `macos` job, see [testing.md](testing.md#what-ci-runs)).

To raise one, change the label in every workflow that names it, in the list above and in [testing.md](testing.md#what-ci-runs). The labels GitHub offers, and which image each `-latest` label points to, are in the README of [actions/runner-images](https://github.com/actions/runner-images#available-images). A job's log names the image it ran on, under "Set up job", "Runner Image".

### Container images

- Pinned by the digest of the multi-architecture index; raise with the digest the registry gives the tag then.
- The Arch image goes with the day in `packaging/test/arch.sh` (its packages come from the Arch archive of that day), and that day decides the `mdbook` the Arch build gets.

### After raising a tool

After raising one, let the workflows that use it run (push to a branch; start the Packages workflow by hand if no path it watches changed) before the next release.
