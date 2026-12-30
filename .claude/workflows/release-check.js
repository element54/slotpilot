export const meta = {
  name: 'release-check',
  description:
    'The check before a release: review, security, docs, update test and series test, dependencies, interfaces, pictures, rules, untested list, soak run, changelog draft; a verified report, nothing changed in the repository',
  whenToUse:
    'Before every release of SlotPilot, on the commit to be released (docs/development/releasing.md, "Before a release: the check"). Args: { out, previous?, notes?, backup?, soakMinutes?, language? }',
  phases: [
    { title: 'Prepare and read', detail: 'build both versions; review, docs and rules, changes since the release' },
    { title: 'Run', detail: 'docs against the app, update test and series test, pictures, soak run' },
    { title: 'Verify and report', detail: 'try to refute every finding, write the report' },
  ],
}

// The steps and how they map to agents (at most nine):
//   build      6 dependencies and licences (and the builds the others use)
//   review     1 code review, 2 security review
//   docs       3 docs review, 9 rule check
//   changes    7 interface diff, 10 untested list, 12 changelog summary
//   behaviour  4 docs against behaviour
//   update     5 update test, series test
//   pictures   8 picture comparison
//   soak       11 soak run
//   report     verifies every finding and writes the report
// See docs/development/releasing.md, "Before a release: the check".

const a = args || {}
if (typeof a.out !== 'string' || a.out === '' || !a.out.startsWith('/')) {
  throw new Error('release-check needs args.out: an absolute path of a folder outside the repository')
}
const OUT = a.out.replace(/\/+$/, '')
const WORK = `${OUT}/work`
const PREVIOUS = a.previous || null
const PREV_TEXT = PREVIOUS
  ? `\`${PREVIOUS}\``
  : 'the last release tag (`git describe --tags --abbrev=0`)'
// The length of the soak run before a release, in minutes.
const SOAK_MINUTES = Number.isFinite(a.soakMinutes) && a.soakMinutes > 0 ? a.soakMinutes : 20
const LANGUAGE = a.language || 'German'

const COMMON = `
You are one agent of SlotPilot's check before a release (docs/development/releasing.md, section "Before a release: the check"; read it first). The repository is your current working directory (\`git rev-parse --show-toplevel\`). The check only reports: it changes nothing in the repository.

Ground rules:
- Do not edit, add, delete, stage or commit anything tracked, and do not commit or push at all. Only ignored build output may change (\`target/\`, \`ui/dist/\`, \`ui/node_modules/\`, \`docs/user/book/\`). Note \`git status --porcelain\` when you start and check it is the same when you end; report it if not.
- The output folder is ${OUT}. Your scratch files go to ${WORK}/<your job>/ (make it). Never write into the repository.
- The previous release is ${PREV_TEXT}; "changed since the release" means \`git diff <previous>..HEAD\` and \`git log <previous>..HEAD\`, and those areas get the closest look. Also note uncommitted changes (\`git status\`), which the check sees but a release would not contain.
- Services you start: always with a scratch data folder (\`SLOTPILOT_DATA_DIR\` under ${WORK}/<your job>/), never the real one (~/.config/slotpilot and the like); on a free port of 127.0.0.1 (\`SLOTPILOT_ADDR=127.0.0.1:<port>\`; find one with \`node -e "const s=require('net').createServer().listen(0,'127.0.0.1',()=>{console.log(s.address().port);s.close()})"\`); \`--no-browser\`. Note each PID and stop every process you started before you end; never stop processes you did not start.
- Cargo: HEAD is built from the repository into its usual \`target/\`. Cargo locks a target folder, so agents that build the same sources at once wait for each other instead of clashing. Never build another source tree (the previous version's worktree) into that folder: the previous version has its own, ${WORK}/target-previous. (Should two source trees ever have to share one target folder, each needs its own \`__CARGO_DEFAULT_LIB_METADATA\` salt and its crate files touched first, \`find crates -type f \\( -name '*.rs' -o -name Cargo.toml \\) -exec touch {} +\`, so cargo takes no artifact of the other tree by its timestamps; this check avoids that.) Prefer the binaries built already in ${WORK}/bin/ (below) over building again.
- Long commands: the Bash tool stops a foreground command after 10 minutes; run longer ones in the background with their output in a log file under ${WORK}/<your job>/ and poll it.
- Rules of the repository (CLAUDE.md): requirement IDs and the private notes' paths never go into anything tracked; the protocols of the Cockpit-XP devices are never described in tracked files, only implemented. Your findings may point at such things by file and line, but do not repeat a private path or a description of a protocol in your findings: name the file and line.
- Every finding must be verified by you before you report it: read the code at the place, follow the call, run a test or reproduce it where you can. Give \`location\` as \`path:line\` (or \`path:line-line\`; a command for runtime findings). Leave out what you could not make sure of, or report it with \`selfVerified: false\` and say why.
- Severity: \`high\` blocks the release (lost or wrong data, a wrong race result, a hole that lets someone without the role change data or stop a race, a handbook instruction that fails, an unmarked breaking change, a failed update test or series test); \`medium\` should be fixed before the release or soon after; \`low\` minor; \`note\` worth knowing, no action.
- Write titles, evidence and suggestions in ${LANGUAGE} (the maintainer reads ${LANGUAGE}); keep code, paths, commands and quoted docs as they are.
- In \`notChecked\` list honestly what you left out or could not run, and why.
`

const FINDING = {
  type: 'object',
  properties: {
    check: { type: 'string', description: 'The step, e.g. "1 Code review", "5 Update test"' },
    title: { type: 'string' },
    severity: { type: 'string', enum: ['high', 'medium', 'low', 'note'] },
    location: { type: 'string', description: 'path:line, or the command for a runtime finding' },
    evidence: { type: 'string', description: 'What shows it: the code, the output, the steps to reproduce' },
    suggestion: { type: 'string' },
    selfVerified: { type: 'boolean' },
  },
  required: ['check', 'title', 'severity', 'location', 'evidence', 'suggestion', 'selfVerified'],
}

const RESULT_PROPERTIES = {
  summary: { type: 'string', description: 'A short verdict of your steps' },
  findings: { type: 'array', items: FINDING },
  notChecked: { type: 'array', items: { type: 'string' } },
  artifacts: {
    type: 'array',
    items: { type: 'string' },
    description: 'Files you wrote under the output folder (reports, logs, pictures), absolute paths',
  },
  extra: {
    type: 'string',
    description: 'Markdown the report should carry as it is: lists, drafts, measurements (may be empty)',
  },
}
const RESULT = {
  type: 'object',
  properties: RESULT_PROPERTIES,
  required: ['summary', 'findings', 'notChecked', 'artifacts', 'extra'],
}
const BUILD = {
  type: 'object',
  properties: {
    ...RESULT_PROPERTIES,
    previous: { type: 'string', description: 'The previous release tag' },
    head: { type: 'string', description: 'The commit checked, short hash, with "+ uncommitted changes" if any' },
    headBinary: { type: 'string' },
    previousBinary: { type: 'string', description: 'Empty if the build failed' },
    previousWorktree: { type: 'string', description: 'Empty if it could not be made' },
    uiDist: { type: 'string' },
  },
  required: [
    'summary', 'findings', 'notChecked', 'artifacts', 'extra',
    'previous', 'head', 'headBinary', 'previousBinary', 'previousWorktree', 'uiDist',
  ],
}
const REPORT = {
  type: 'object',
  properties: {
    report: { type: 'string', description: 'Absolute path of the report' },
    confirmed: { type: 'number' },
    refuted: { type: 'number' },
    unclear: { type: 'number' },
    high: { type: 'number' },
    summary: { type: 'string', description: 'Five lines at most, in the report language' },
  },
  required: ['report', 'confirmed', 'refuted', 'unclear', 'high', 'summary'],
}

// ---------------------------------------------------------------------------
// Phase 1: the builds, and the jobs that only read.

phase('Prepare and read')

const buildPrompt = `${COMMON}
Your job: **the builds the other agents use**, then **step 6, dependencies and licences**.

A. Builds (do these first; other agents wait for them):
1. \`mkdir -p ${WORK}/bin ${WORK}/build\`. Resolve the previous tag (${PREV_TEXT}) and HEAD's short hash; note uncommitted changes.
2. The UI: \`pnpm --dir ui install --frozen-lockfile\`, \`pnpm --dir ui build\`, then copy \`ui/dist\` to ${WORK}/ui-dist (\`cp -r ui/dist ${WORK}/ui-dist\`), so services of other agents serve a copy that later builds do not replace.
3. The handbook: \`mdbook build docs/user\` (mdBook 0.5.4; served by debug builds from \`docs/user/book/\`).
4. HEAD's service: \`cargo build -p slotpilot-server\` in the repository (its usual \`target/\`), then copy \`target/debug/slotpilot-server\` to ${WORK}/bin/slotpilot-server-head.
5. The previous version: \`git worktree add --detach ${WORK}/previous <previous tag>\`, then in it \`CARGO_TARGET_DIR=${WORK}/target-previous cargo build -p slotpilot-server\` (a target folder of its own, never the repository's), and copy \`${WORK}/target-previous/debug/slotpilot-server\` to ${WORK}/bin/slotpilot-server-previous. In the worktree also \`pnpm --dir ui install --frozen-lockfile\` (offline from the store if it can), for its picture scripts. Leave the worktree and its target folder in place: the pictures and the update test use them, and the last agent removes them.
6. Check both binaries start: \`<binary> --help\`.

B. Step 6, dependencies and licences:
- \`cargo deny --all-features check advisories licenses\` (as CI; install nothing: if cargo-deny is missing, say so in notChecked). Each advisory: does it affect SlotPilot (is the code path used)? A licence not allowed is high.
- \`pnpm --dir ui audit --prod\` and \`pnpm --dir ui audit\` (the first is what ships; the second only tools). Each advisory: shipped or not, reachable or not.
- Third-party notices: \`packaging/build.sh\` copies the notices of Lucide and libheif-js; \`crates/slotpilot-server/third-party/\` holds those of Swagger UI and mdBook (docs/development/building.md, "Third-party licences"). Check they match the versions in \`ui/pnpm-lock.yaml\` and the pinned mdBook, and that new dependencies since the previous tag (\`git diff <previous>..HEAD -- Cargo.lock ui/pnpm-lock.yaml\`) have allowed licences and are covered.
- The pinned tools (releasing.md, "Raising the pinned tools"): for each, the pinned version and whether a newer one exists (look it up on the web if you can: crates.io, npm, GitHub releases; else say you could not). Newer is a note, unless the pinned one has a known problem.
- \`cargo machete --with-metadata\` if installed.

Return the paths in the fields of the schema (empty strings for what failed, with the reason in findings or notChecked); put the versions table of the pinned tools into \`extra\`.`

const reviewPrompt = `${COMMON}
Your job: **step 1, code review**, and **step 2, security review**, weighted to what changed since the previous release.

1. \`git diff --stat <previous>..HEAD\` and \`git log --oneline <previous>..HEAD\`: list the changed areas (crates, UI parts). Read the matching file in docs/development/ for each area first (the index is docs/development/README.md).
2. Code review: read each change with enough context to judge it (the callers, the tests). Look for correctness bugs: wrong logic, missed cases (empty, one, many, a lane without a driver, a team, heats, a pause, a restart, a crash mid-run and the journal), races between threads (the publish lock, the session), error handling that loses data, what an update does to files and the database of an installed version, the UI showing stale or wrong state. Look at the rest of the code only where the change touches it.
3. Security review of the changed areas: roles and rights (which role each route and command needs, \`required_role\`, admin-only routes, login-only routes, API tokens and what they can do), logins and sessions, plugins (approval, what their code can reach), uploads and imports (size limits, paths inside archives, the body read before the role is checked), the network (CORS, the origin check, the WebSocket, what is served without a login). Earlier reviews found bodies read before the role check and plugin code acting with the viewer's rights; check the new code does not repeat such patterns.
4. Verify every finding: show the exact lines and the path that leads there; run a focused test where it settles the question (\`cargo test -p <crate> <name>\`, \`pnpm --dir ui test <filter>\`) without changing any file; a reproduction against a running service (scratch data folder, free port, ${WORK}/bin/slotpilot-server-head once it exists, or \`cargo build -p slotpilot-server\`) is welcome where cheap.
5. Use \`check\` "1 Code review" or "2 Security review". In \`extra\`, list the areas you read and how deeply.`

const docsPrompt = `${COMMON}
Your job: **step 3, docs review**, and **step 9, rule check**.

Step 3: the handbook (docs/user/src, its SUMMARY.md and introduction), docs/development/*.md, docs/API.md, README.md and CONTRIBUTING.md.
- Correct: commands, paths, file names, settings, defaults and limits named in the docs exist as written (grep the code and schemas; \`schemas/slotpilot.limits.json\` for limits).
- Complete: what changed since the previous release (\`git diff --stat <previous>..HEAD -- crates ui/src\`, the commits) is described where CLAUDE.md says every change must be: docs/development, the handbook, docs/API.md.
- Consistent: the README's highlights and the handbook's introduction match the topic pages; the same thing is named the same everywhere (the handbook's glossary, docs/user/src/reference/glossary.md); English throughout.
- Links: \`mdbook build docs/user\` then \`lychee '*.md' 'docs/**/*.md' 'docs/user/book/**/*.html'\` (offline, lychee.toml; mdBook 0.5.4 and lychee 0.24.2). If a tool is missing, say so.
- Pictures: \`<!-- screenshot: … -->\` markers without a picture, and pictures of pages whose UI changed since the release while the picture did not (\`git log <previous>..HEAD -- docs/user/src/images\` against the UI changes): list them as candidates for \`pnpm screenshots\`, which the maintainer runs after the check.

Step 9: rules of CLAUDE.md, with the script made for it:
\`pnpm --dir ui rule-check --since <previous>${a.notes ? ` --notes ${a.notes}` : ''} --json ${WORK}/docs/rule-check.json > ${WORK}/docs/rule-check.md\`
(${a.notes ? 'the requirement IDs come from the names of the notes\' files' : 'no notes folder was given, so requirement IDs are found only by their shape'}). Judge every finding marked "judge" (most tokens shaped like an ID are not one); report the certain ones and those you judge real. Also: every UI text in en and de (\`pnpm --dir ui check\` holds the catalogues to each other; look at texts added since the release in ui/src/lib/i18n/de.ts for English left in the German catalogue and for the glossary's German terms).
Use \`check\` "3 Docs review" or "9 Rule check".`

const changesPrompt = `${COMMON}
Your job: **step 7, interface diff**, **step 10, untested list**, and **step 12, changelog summary**.

Step 7, interfaces since the previous release:
- \`git diff <previous>..HEAD -- schemas/openapi.json ui/public/slotpilot-plugin.d.ts 'schemas/*.json' schemas/slotpilot.limits.json\`.
- For each change decide whether it breaks other programs (the HTTP API and WebSocket, docs/API.md), plugins (the type file), or files of an installed version (track and race profiles, extension manifests, exported results, backups): a field or path removed or renamed, a type or meaning changed, a value refused that was accepted, a limit lowered, an error code changed.
- Each breaking change must come with a commit marked \`!\` and a \`BREAKING CHANGE:\` footer (\`git log <previous>..HEAD --format='%h %s%n%b'\`), so the changelog shows it; and docs/API.md must describe the new state. An unmarked breaking change is high.

Step 10, untested list: what is new since the previous release and was tried only with fakes, the simulator or tests, not on a real track or device.
- Sources: the commits since the release; CLAUDE.md's "Tried on a real track so far" and "Not tried yet"; the handbook's hardware pages.${a.notes ? `\n- The maintainer's local task notes in ${a.notes} (read only, never quote private paths or IDs into your result; describe the behaviour): what they say was done since the release (by date or status) and how it was tested.` : '\n- No notes folder was given: work from the repository alone and say so.'}
- Put into \`extra\` a list in two parts: (a) English lines for the release notes ("Not yet tried on a real track: …"), without IDs; (b) a list for the next track test, what to try and what to look for.

Step 12, changelog summary (a draft only, never committed):
- \`git-cliff --unreleased\` (if installed) and \`git-cliff --bumped-version\`; check the suggestion against the table in releasing.md ("Version numbers").
- Draft the summary of the coming version for cliff.toml's template, as 0.2.0 has one (releasing.md, "Summaries of later versions"): English, short points grouped by area, for the people who use SlotPilot, with "Upgrading from <previous>" in the words of the handbook's updates page; in a fenced block in \`extra\`, ready to go into an \`elif version == "vX.Y.Z"\` branch.
- Check the README's highlights and the handbook introduction against what the version adds: what is missing, what is no longer true.
Use \`check\` "7 Interface diff", "10 Untested list" or "12 Changelog summary".`

const build = agent(buildPrompt, { label: 'Build, dependencies', phase: 'Prepare and read', schema: BUILD })
const readers = [
  agent(reviewPrompt, { label: 'Code and security review', phase: 'Prepare and read', schema: RESULT }),
  agent(docsPrompt, { label: 'Docs review, rule check', phase: 'Prepare and read', schema: RESULT }),
  agent(changesPrompt, { label: 'Interfaces, untested, changelog', phase: 'Prepare and read', schema: RESULT }),
]

const built = await build
if (built === null) log('The build agent returned nothing; the run agents build what they need themselves.')
const B = built || {}
const HEAD_BIN = B.headBinary || ''
const PREV_BIN = B.previousBinary || ''
const PREV_SRC = B.previousWorktree || ''
const PREV_TAG = B.previous || PREVIOUS || ''
const UI_DIST = B.uiDist || ''
const BUILT = `
What the build agent made (use it; build only what is missing):
- previous release: ${PREV_TAG || 'unknown, resolve it yourself'}; HEAD: ${B.head || 'unknown'}
- HEAD's service: ${HEAD_BIN || 'not built: run `cargo build -p slotpilot-server` in the repository and copy the binary under ' + WORK + '/bin/'}
- the previous version's service: ${PREV_BIN || 'not built'}; its worktree: ${PREV_SRC || 'not made'} (target folder ${WORK}/target-previous)
- the UI, built: ${UI_DIST || 'not built'} (serve it with \`SLOTPILOT_UI_DIR\`)
`

// ---------------------------------------------------------------------------
// Phase 2: the jobs that run the app.

phase('Run')

const behaviourPrompt = `${COMMON}${BUILT}
Your job: **step 4, docs against behaviour**: do the handbook's claims hold?

1. Group the handbook's chapters (docs/user/src/SUMMARY.md): getting started; race control (each page); operations (each page); hardware; reference. For every group check its concrete claims (buttons and what they do, settings and their defaults, limits, what happens when, who may do it) against the code and its tests: find the code that does it, and the test that proves it. Sample where a chapter is long, but take every claim of the pages changed since the release (\`git diff --stat <previous>..HEAD -- docs/user/src\`).
2. For the chapters changed since the release, also reproduce their UI claims in the running app: start HEAD's service (\`SLOTPILOT_DATA_DIR=${WORK}/behaviour/data SLOTPILOT_ADDR=127.0.0.1:<free port> SLOTPILOT_UI_DIR=${UI_DIST || '<repo>/ui/dist'} <HEAD binary> --no-browser\`), create the first administrator over the API (\`POST /api/setup\`), add what the page needs (a track profile on the simulator, drivers, a race profile), and drive the UI with Playwright: write throwaway scripts under ${WORK}/behaviour/ that load it with \`createRequire('<repo>/ui/package.json')('playwright')\` and launch Chromium (Playwright's own if installed, else \`chromium\` on the PATH, or \`SLOTPILOT_SCREENSHOT_BROWSER\`). The simulator takes passes as commands (\`POST /api/commands\` with \`{"type":"sim_pass","lane":0}\` and \`sim_leave\`); \`ui/scripts/race.ts\` and \`ui/scripts/screenshots.ts\` show how races are driven and pages opened. Take a screenshot of each claim you check into ${WORK}/behaviour/ and name it in the finding.
3. Missing features, both ways: described but not there (or not reachable in the UI), and there but undocumented (a setting, a page, a command since the release that no handbook page mentions).
4. Stop the service and the browser at the end.
Use \`check\` "4 Docs against behaviour". In \`extra\`, a table of chapter groups with what was checked how (code, test, app).`

const updatePrompt = `${COMMON}${BUILT}
Your job: **step 5, update test**: an installation of the previous release updated to HEAD.

1. Run the script made for it (ui/scripts/update-test.ts; read its header and docs/development/releasing.md for what it does):
\`pnpm --dir ui update-test ${OUT}/update-test --previous ${PREV_TAG || '<previous tag>'}${PREV_SRC ? ` --previous-src ${PREV_SRC}` : ''}${PREV_BIN ? ` --previous-binary ${PREV_BIN}` : ''}${HEAD_BIN ? ` --current-binary ${HEAD_BIN}` : ''}${a.backup ? ` --backup ${a.backup}` : ''} > ${WORK}/update/run.log 2>&1\`
(in the background if it may take over 10 minutes; without the binaries it builds them, the previous one into ${OUT}/update-test/target-previous). It writes ${OUT}/update-test/update-test.md and .json.
2. Every failed step is a finding (high): find the cause in the code (migrations in crates/slotpilot-store, profile and file formats, the journal and its rules version, backup restore) and say where.
3. Every note: look at it. Fields "gone" or with "other values" in the comparison may be a format that moved a field (then say where it went and that nothing is lost) or real loss (a finding). A backup before the update is written only when the database has migrations pending: check that matches \`git diff <previous>..HEAD -- crates/slotpilot-store/src/db.rs\` and the migrations.
4. The way back: from the script's notes and the diff of formats since the release (database schema version, profile format versions, the backup format, extension manifests, the journal's rules version), what the previous version can no longer read after the update. Put it into \`extra\` as a note for the report only: the handbook and the changelog describe updates, not the way back, so its absence there is no finding.
${a.backup ? '5. The real backup given: report what it held after the restore (the counts) and anything refused.' : '5. No real backup was given: say so in notChecked.'}
6. The series test, also part of step 5 (docs/development/releasing.md, "The series test"): needed if anything changed since the previous release that a series is made of: series, race days, results, drivers, cars, teams, profiles or the package of a series. Look at \`git diff --stat <previous>..HEAD -- crates/slotpilot-core crates/slotpilot-store crates/slotpilot-server schemas\` and the commits behind it; in doubt run it, it takes about a minute. After the update test, not beside it:
\`mkdir -p ${WORK}/series && TMPDIR=${WORK}/series ${HEAD_BIN ? `SLOTPILOT_SERVER_BINARY=${HEAD_BIN} ` : ''}pnpm --dir ui series-test > ${OUT}/series-test.log 2>&1\`
It ends with code 1 if a step failed. Every step with FAIL is a finding (high): the lines below it say what was not as it should be; a step that only says it needs what an earlier one made is no finding of its own. Run it again with \`--keep\` to look at the data and the packages (the log then names the folder below ${WORK}/series), and find the cause in the code (crates/slotpilot-store/src/series_package). A failure that comes in one run only is a finding too: say how often of how many runs.
In \`extra\`: whether it ran and why, or why it was not needed, the number of its steps passed and failed, and its last line. If it was needed and could not run, say so in notChecked.
Use \`check\` "5 Update test" for both. List ${OUT}/update-test/update-test.md and, if it ran, ${OUT}/series-test.log in artifacts.`

const picturesPrompt = `${COMMON}${BUILT}
Your job: **step 8, picture comparison** of the race views and certificate designs: the previous release against HEAD (docs/development/building.md, "Comparing the race views").

1. The previous release, twice (two references mask the noise): in its worktree ${PREV_SRC || '(make one: `git worktree add --detach ' + WORK + '/previous <previous tag>`, then `pnpm --dir ' + WORK + '/previous/ui install --frozen-lockfile`)'}:
\`cd <that worktree>/ui && CARGO_TARGET_DIR=${WORK}/target-previous pnpm viewshots ${OUT}/viewshots/previous-1\`, then the same into ${OUT}/viewshots/previous-2. Its target folder holds the previous build already, so cargo only checks it. If the previous release has no \`pnpm viewshots\`, say so and compare HEAD against nothing (notChecked).
2. HEAD: in the repository, \`SLOTPILOT_SERVER_BINARY=${HEAD_BIN || '<HEAD binary>'} pnpm --dir ui viewshots ${OUT}/viewshots/head\` (the variable lets the script take the binary built already).
3. \`pnpm --dir ui viewshots compare ${OUT}/viewshots/previous-1 ${OUT}/viewshots/previous-2 ${OUT}/viewshots/head ${OUT}/viewshots/diff\`; keep its output in ${OUT}/viewshots/compare.txt.
4. For each picture that differs, is new or missing: look at it and its diff picture (the Read tool shows PNG files) and find the commit since the release that explains it (\`git log <previous>..HEAD -- ui/src/views ui/src/lib/blocks ui/src/certificates ...\`). Intended (a commit meant it): a note naming the commit. Not intended, or worse than before (cut text, overlap, wrong colours in one scheme): a finding with the picture's path as location.
5. Each run takes a few minutes and builds the UI into \`ui/dist\` of its tree, which is ignored output.
Use \`check\` "8 Picture comparison". Put the comparison's table of pictures that differ into \`extra\`, with the paths of their diff pictures relative to ${OUT} (the report links them).`

const soakPrompt = `${COMMON}${BUILT}
Your job: **step 11, soak run**: a long simulated race on HEAD.

1. Run the script made for it (ui/scripts/soak.ts; read its header): a time race of ${SOAK_MINUTES} minutes on the simulator with fuel, tire wear, random rain, race control's rain and dry calls, a chaos stop (every 15 minutes in a race of half an hour or more), and the service killed halfway and the race continued:
\`SLOTPILOT_SERVER_BINARY=${HEAD_BIN || '<HEAD binary>'} pnpm --dir ui soak ${OUT}/soak --minutes ${SOAK_MINUTES} > ${WORK}/soak/run.log 2>&1\`
It runs as long as the race and more: start it in the background and poll the log every few minutes (\`sleep 300\` between looks, each under the 10-minute limit) until it ends. It writes ${OUT}/soak/soak.md and soak.json.
2. Judge the numbers: memory over the run (growth per hour after the restart, reckoned from the minutes measured, so rough in a short run; steady or growing?), the database and the journal's size (does the journal grow with every pass as expected, is it cleared after the race?), latency from a pass to the snapshot (p95 and max against the latency target in docs/development/architecture.md), the restart (offered, laps kept, time to answer), the result saved. A lost lap, no recovery offer or no result is high; steady memory growth that would matter over an evening of races is medium.
3. If it fails part of the way, look at the log and the data folder (${OUT}/soak/data) for the cause in the code.
Use \`check\` "11 Soak run". Put the table of soak.md into \`extra\`.`

const runners = [
  agent(behaviourPrompt, { label: 'Docs against behaviour', phase: 'Run', schema: RESULT }),
  agent(updatePrompt, { label: 'Update test, series test', phase: 'Run', schema: RESULT }),
  agent(picturesPrompt, { label: 'Picture comparison', phase: 'Run', schema: RESULT }),
  agent(soakPrompt, { label: 'Soak run', phase: 'Run', schema: RESULT }),
]

const names = [
  'Code and security review', 'Docs review, rule check', 'Interfaces, untested, changelog',
  'Docs against behaviour', 'Update test, series test', 'Picture comparison', 'Soak run',
]
const results = await Promise.all([...readers, ...runners])
const jobs = [{ name: 'Build, dependencies', result: built }].concat(
  results.map((result, i) => ({ name: names[i], result })),
)
const missing = jobs.filter((job) => job.result === null).map((job) => job.name)
if (missing.length > 0) log(`No result from: ${missing.join(', ')}; the report names them as not run.`)
const findingCount = jobs.reduce((n, job) => n + ((job.result && job.result.findings) || []).length, 0)
log(`${findingCount} findings from ${jobs.length - missing.length} jobs; verifying.`)

// ---------------------------------------------------------------------------
// Phase 3: verify every finding and write the report.

phase('Verify and report')

const reportPrompt = `${COMMON}
Your job: **verify every finding of the check adversarially and write the report** in ${LANGUAGE}, as ${OUT}/bericht.md (or report.md if the language is English), beside the pictures and the other outputs in ${OUT}.

The results of the eight jobs (JSON; a job with \`null\` did not finish: name it as not run):
\`\`\`json
${JSON.stringify(jobs, null, 1)}
\`\`\`

1. Verify: for each finding (all severities but \`note\`; notes only skim), try to refute it. Open the location, read the code around it and its callers and tests, rerun the command or look at the artifact (pictures with the Read tool, the update test's and soak run's reports, the series test's log). Verdicts: \`bestätigt\` (confirmed: you saw it yourself), \`widerlegt\` (refuted: say why), \`unklar\` (could not settle it: say what is missing). Adjust a severity that is too high or too low, and say so. Merge findings that are the same thing. A finding without a precise location you cannot find is \`unklar\`. Work through high ones first; if time runs short, mark the rest \`nicht nachgeprüft\` rather than guessing.
2. The report, in ${LANGUAGE}, modelled on the earlier review reports of this project:
   - Title with date and the commit checked (and the previous release), one paragraph on how the check ran (which jobs, what was run, what not).
   - "Übersicht": a table per step (the twelve steps) with counts by severity (h/m/n) and a one-line verdict; then "Zuerst angehen" (the high ones, each with its location and a one-line fix), "Danach" (medium, grouped), "Zu entscheiden" (findings that need the maintainer's decision, with the options), "Doppelt gemeldet" if any.
   - A section per step: a table \`| ID | Befund | Stelle | Vorschlag | Risiko |\` with IDs by step (REV- review, SEC- security, DOC- docs, VER- docs against behaviour, UPD- update test and series test, DEP- dependencies, API- interfaces, BLD- pictures, REG- rules, UNG- untested, DAU- soak, CHG- changelog), the verdict in the text; then what the job's \`extra\` carries (measurements, lists, tables), linking pictures by paths relative to ${OUT} (e.g. \`viewshots/diff/…png\`) so they open beside the report.
   - "Ungetestet" (the list for the release notes and the next track test) and "Entwurf Changelog-Zusammenfassung" (the draft in its fenced block, in English as it would go into cliff.toml, with a ${LANGUAGE} note on what to check).
   - "Verworfen": refuted findings, one line each with the reason.
   - "Nicht geprüft": everything the jobs and you left out, and why.
   Never write a private path into the report: name file and line.
3. Clean up what the check made, and nothing else: \`git worktree remove --force ${WORK}/previous\` (if it exists) and \`git worktree prune\`; then delete the previous version's target folder by its literal path, \`rm -rf -- '${WORK}/target-previous'\` (and \`'${OUT}/update-test/target-previous'\` if the update test made one). Check \`git status --porcelain\` shows nothing the check made, and that no service the check started still runs (\`pgrep -af slotpilot-server\` against the binaries under ${WORK}/bin; stop only those).
Return the report's path and the counts.`

const report = await agent(reportPrompt, { label: 'Verify and report', phase: 'Verify and report', schema: REPORT })
if (report === null) {
  log(`The report agent returned nothing; the jobs' results are in the workflow's journal. Clean up ${WORK}/previous and ${WORK}/target-previous by hand.`)
  return { report: null, jobs }
}
log(`Report: ${report.report} (${report.confirmed} confirmed, ${report.unclear} unclear, ${report.refuted} refuted, ${report.high} high)`)
return report
