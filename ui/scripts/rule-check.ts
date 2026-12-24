// The rule check of the check before a release (see "Before a release: the
// check" in `docs/development/releasing.md`): the naming rule and the rules
// for private material of `CLAUDE.md`, over every file the repository
// tracks (their names too), the commit messages since the last release and
// the changelog's coming section, and the UI texts of the components
// changed since then. Run by hand, never in CI:
//
//   pnpm rule-check [--since <tag>] [--forbidden <file>] [--notes <folder>]
//                   [--private <path>]... [--json <file>]
//
// - Forbidden words: the names that must not appear, given from outside
//   the repository (a file, or SLOTPILOT_FORBIDDEN_WORDS), so this script
//   never holds them itself. Without them this part is skipped, and says so.
//   The program whose data can be imported may be named in the files of
//   `importNamePaths`, and only there; its name is read from the file of
//   that format.
// - Requirement IDs: those named by the files of the notes folder (certain),
//   and tokens shaped like one (`XQ-12`, to judge).
// - Private paths: the notes folder, the paths given with --private and the
//   home folder, each also as written from the repository (`../<folder>`)
//   (certain). They come from the arguments, never from here. `CLAUDE.md`
//   states the rules and names the private folder, so it is left out of
//   this part.
// - UI texts: text written out in the markup of `.svelte` files changed since
//   the tag, not taken from the catalogues (to judge); the catalogues
//   themselves are held to each other by TypeScript (`pnpm check`).
//
// It prints the findings as Markdown (the forbidden words only by their
// place in the list) and ends with code 1 if any is certain. It changes
// nothing.

import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fail, repoDir } from './service.ts';
import {
  failed,
  forbiddenIn,
  idsFromNames,
  importFormatFile,
  importProgramName,
  parseArgs,
  parseWordList,
  privateForms,
  reportMarkdown,
  scan,
  svelteTexts,
  type Finding,
  type Rules,
} from './rule-check-lib.ts';

function git(...args: string[]): string {
  const done = spawnSync('git', args, {
    cwd: repoDir,
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
  });
  if (done.status !== 0) fail(`git ${args.join(' ')}: ${done.stderr.trim()}`);
  return done.stdout;
}

/** Every file below `dir`, by its path relative to `dir`. */
function filesBelow(dir: string): string[] {
  const found: string[] = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...filesBelow(path).map((p) => join(entry.name, p)));
    else found.push(entry.name);
  }
  return found;
}

/** Files whose ID-like tokens are not words: pictures, lock files, fonts. */
const noIdLike = /\.(svg|lock|woff2?|ttf|otf)$|(^|\/)pnpm-lock\.yaml$|(^|\/)Cargo\.lock$/;

function main() {
  let args;
  try {
    args = parseArgs(process.argv.slice(2));
  } catch (error) {
    fail(error instanceof Error ? error.message : String(error));
  }
  const since = args.since ?? git('describe', '--tags', '--abbrev=0').trim();
  const forbiddenText = args.forbidden
    ? readFileSync(resolve(args.forbidden), 'utf8')
    : (process.env.SLOTPILOT_FORBIDDEN_WORDS ?? '');
  const forbidden = parseWordList(forbiddenText);
  const notes = args.notes ? resolve(args.notes) : null;
  if (notes !== null && !existsSync(notes)) fail(`No notes folder ${notes}.`);
  const ids = notes === null ? [] : idsFromNames(filesBelow(notes));
  // The repository, and its main worktree if this is another one.
  const common = resolve(repoDir, git('rev-parse', '--git-common-dir').trim());
  const privatePaths = privateForms(
    [homedir(), ...(notes === null ? [] : [notes]), ...args.private.map((path) => resolve(path))],
    [repoDir, dirname(common)],
  );
  const rules: Rules = { forbidden, ids, privatePaths, idLike: true };
  const findings: Finding[] = [];

  const formatFile = join(repoDir, importFormatFile);
  const importName = existsSync(formatFile)
    ? importProgramName(readFileSync(formatFile, 'utf8'))
    : null;

  // Every tracked file, and its name.
  const files = git('ls-files', '-z').split('\0').filter(Boolean);
  for (const file of files) {
    const path = join(repoDir, file);
    findings.push(
      ...scan(file, file, { ...rules, ids: [], idLike: false, privatePaths: [] }).map((f) => ({
        ...f,
        line: 0,
      })),
    );
    // Submodules are folders; very large files are no text.
    if (!existsSync(path) || !statSync(path).isFile() || statSync(path).size > 8 * 1024 * 1024) {
      continue;
    }
    const bytes = readFileSync(path);
    if (bytes.subarray(0, 8000).includes(0)) continue;
    const found = scan(file, bytes.toString('utf8'), {
      ...rules,
      forbidden: forbiddenIn(file, forbidden, importName),
      idLike: !noIdLike.test(file),
    });
    findings.push(
      ...(file === 'CLAUDE.md' ? found.filter((f) => f.rule !== 'private-path') : found),
    );
  }

  // The commit messages since the tag.
  const log = git('log', '--format=%h%x1f%B%x1e', `${since}..HEAD`);
  for (const entry of log.split('\x1e')) {
    const [hash, message] = entry.trim().split('\x1f');
    if (hash && message !== undefined) findings.push(...scan(`commit ${hash}`, message, rules));
  }

  // The changelog's coming section, as git-cliff makes it (if installed).
  const cliff = spawnSync('git-cliff', ['--unreleased', '--strip', 'all'], {
    cwd: repoDir,
    encoding: 'utf8',
  });
  const changelogNote =
    cliff.status === 0
      ? 'the coming section of the changelog (git-cliff --unreleased) checked'
      : 'git-cliff not found: the coming section of the changelog not checked (its commits are)';
  if (cliff.status === 0) findings.push(...scan('changelog (unreleased)', cliff.stdout, rules));

  // UI texts of the components changed since the tag.
  const changed = git('diff', '--name-only', '--diff-filter=AM', `${since}..HEAD`, '--', 'ui/src')
    .split('\n')
    .filter((file) => file.endsWith('.svelte') && existsSync(join(repoDir, file)));
  for (const file of changed) {
    findings.push(...svelteTexts(file, readFileSync(join(repoDir, file), 'utf8')));
  }

  const notesLine = [
    `Checked ${files.length} tracked files, the commits since ${since} and ${changed.length} changed components; ${changelogNote}.`,
    forbidden.length > 0
      ? `${forbidden.length} forbidden word(s) given.`
      : 'No forbidden words given (--forbidden or SLOTPILOT_FORBIDDEN_WORDS): that part was skipped.',
    notes === null
      ? 'No notes folder given: requirement IDs only by their shape.'
      : `${ids.length} requirement ID(s) from the notes in ${notes}.`,
  ].join('\n');
  const page = `${reportMarkdown(findings, forbidden)}\n${notesLine}\n`;
  console.log(page);
  if (args.json) {
    writeFileSync(
      resolve(args.json),
      `${JSON.stringify({ since, forbidden: forbidden.length, ids, findings }, null, 2)}\n`,
    );
  }
  if (failed(findings)) process.exitCode = 1;
}

main();
