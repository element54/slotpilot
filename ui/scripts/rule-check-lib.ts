// The pure parts of the rule check (`rule-check.ts`): the words and
// patterns it looks for and how it finds them in a text. Tested with Vitest
// (`rule-check-lib.test.ts`). The words that must not appear and the
// private paths come from outside the repository, never from here.

import { relative } from 'node:path';

// ---------------------------------------------------------------------------
// Arguments

export interface RuleCheckArgs {
  /** The tag the commit messages and changed UI files are taken since;
   * the last tag if missing. */
  since: string | null;
  /** A file outside the repository with the forbidden words, one a line. */
  forbidden: string | null;
  /** The owner's notes folder, whose file names give the requirement IDs. */
  notes: string | null;
  /** More private paths to look for (a file of notes beside the
   * repository, say), as given and as seen from the repository. */
  private: string[];
  /** Where to write the findings as JSON. */
  json: string | null;
}

export const usage = `Usage: pnpm rule-check [options]

  --since <tag>       commit messages and changed UI files since this tag (default: the last tag)
  --forbidden <file>  the words that must not appear, one a line (or SLOTPILOT_FORBIDDEN_WORDS,
                      separated by commas or new lines)
  --notes <folder>    the notes folder whose file names are requirement IDs (e.g. tasks/XQ-12.md);
                      its path counts as private
  --private <path>    one more private path (a file or folder outside the repository); repeatable
  --json <file>       also write the findings as JSON`;

export function parseArgs(argv: readonly string[]): RuleCheckArgs {
  const args: RuleCheckArgs = {
    since: null,
    forbidden: null,
    notes: null,
    private: [],
    json: null,
  };
  const valued = {
    '--since': 'since',
    '--forbidden': 'forbidden',
    '--notes': 'notes',
    '--json': 'json',
  } as const;
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (!(arg in valued) && arg !== '--private') {
      throw new Error(`Unknown argument ${arg}.\n\n${usage}`);
    }
    const value = argv[i + 1];
    if (value === undefined || value.startsWith('--')) {
      throw new Error(`${arg} needs a value.\n\n${usage}`);
    }
    if (arg === '--private') args.private.push(value);
    else args[valued[arg as keyof typeof valued]] = value;
    i++;
  }
  return args;
}

/** The words of a list: one a line or separated by commas, each trimmed.
 * Blank lines and lines starting with `#` (after any indent) are left out
 * whole, commas in them included; empty words between commas too. */
export function parseWordList(text: string): string[] {
  return text
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line !== '' && !line.startsWith('#'))
    .flatMap((line) => line.split(','))
    .map((word) => word.trim())
    .filter((word) => word !== '');
}

// ---------------------------------------------------------------------------
// Requirement IDs

/** Words before a hyphen and a number that are names of standards,
 * licences and algorithms, not requirement IDs (UTF-8, SHA-256, MPL-2.0,
 * CC-BY-4.0, RS-232 …). */
export const technicalPrefixes = new Set([
  'AES',
  'AGPL',
  'BSD',
  'BSL',
  'BY',
  'CC',
  'CRC',
  'CVE',
  'GPL',
  'ISO',
  'LGPL',
  'MD',
  'MIT',
  'MPL',
  'OFL',
  'RFC',
  'RS',
  'SA',
  'SHA',
  'SSH',
  'TLS',
  'UTF',
  'X',
]);

/** The IDs in the names of the notes' files: `XQ-12.md`, `tasks/XQ7.md`,
 * `ZZ-3 something.md`; sorted, each once. */
export function idsFromNames(names: readonly string[]): string[] {
  const ids = new Set<string>();
  for (const name of names) {
    const base = name.split(/[\\/]/).at(-1) ?? '';
    const match = /^([A-Z]{1,3}-?\d{1,4})(?![\dA-Za-z])/.exec(base);
    if (match && !technicalPrefixes.has(match[1].replace(/-?\d+$/, ''))) ids.add(match[1]);
  }
  return [...ids].sort();
}

/** Tokens in `line` shaped like a requirement ID (`XQ-12`, one to three
 * capitals, a hyphen, a number), without the technical names and without
 * versions (`MPL-2.0`); each once. */
export function idLikeTokens(line: string): string[] {
  const found: string[] = [];
  for (const match of line.matchAll(/(?<![\w-])([A-Z]{1,3})-(\d{1,4})(?![\w-]|\.\d)/g)) {
    if (!technicalPrefixes.has(match[1]) && !found.includes(match[0])) found.push(match[0]);
  }
  return found;
}

/** The private paths to look for: each path given (absolute), and as it
 * is written from each of `repos` (the repository and its main worktree)
 * when it lies outside it (`../notes`); without duplicates. */
export function privateForms(paths: readonly string[], repos: readonly string[]): string[] {
  const forms = new Set<string>();
  for (const path of paths) {
    if (path === '') continue;
    forms.add(path);
    for (const repo of repos) {
      const rel = relative(repo, path).split('\\').join('/');
      // Not a folder above the repository (`../..`): only one beside it.
      if (rel.startsWith('../') && !/^(\.\.\/)*\.\.$/.test(rel)) forms.add(rel);
    }
  }
  return [...forms];
}

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

// ---------------------------------------------------------------------------
// The exception for the data import

/** The only file that writes out the name of the race program whose data can
 * be imported: the name of a format there is `<name> (<kind of files>)`. */
export const importFormatFile = 'crates/slotpilot-import/src/formats/cxp/mod.rs';

/** Where that name may stand, exactly as `CLAUDE.md` allows it: the code of
 * the format, the handbook's page of the data import; the UI gets it from the
 * service. Nowhere else, and never in a commit message. */
export const importNamePaths: readonly string[] = [
  importFormatFile,
  'docs/user/src/operations/data-import.md',
];

const plain = (word: string) => word.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');

/** The name of the program in the source of the format file; `null` if there
 * is none. So the name itself stands nowhere else, not here either. */
export function importProgramName(source: string): string | null {
  return /\bname: "([^"(]+?) \([^")]*\)"/.exec(source)?.[1] ?? null;
}

/** The forbidden words that count in the file `where`: all of them, but on
 * `paths` without the ways to write `name`. */
export function forbiddenIn(
  where: string,
  forbidden: readonly string[],
  name: string | null,
  paths: readonly string[] = importNamePaths,
): readonly string[] {
  if (name === null || !paths.includes(where)) return forbidden;
  return forbidden.filter((word) => plain(word) !== plain(name));
}

// ---------------------------------------------------------------------------
// Findings

export type Rule = 'forbidden-word' | 'requirement-id' | 'private-path' | 'ui-text';

export interface Finding {
  rule: Rule;
  /** A file of the repository, or `commit <hash>`. */
  where: string;
  line: number;
  /** What was found. */
  match: string;
  /** The line, cut to 200 characters. */
  text: string;
  /** Certain (an exact word, an ID of the notes, a private path) or only
   * possible (an ID-like token, a text that may not be translated): those
   * are for a person to judge. */
  certain: boolean;
}

export interface Rules {
  forbidden: readonly string[];
  /** The requirement IDs known from the notes. */
  ids: readonly string[];
  /** Paths that point at private things, given from outside: the notes
   * folder, the home folder, the paths given, each also as seen from the
   * repository (`../<folder>`). */
  privatePaths: readonly string[];
  /** Whether to report ID-like tokens that are not known IDs. */
  idLike: boolean;
}

/** The findings in `text` of `where` by `rules`. A forbidden word of four
 * letters or more counts anywhere (also within an identifier), a shorter
 * one only as a word of its own; case is ignored. */
export function scan(where: string, text: string, rules: Rules): Finding[] {
  const findings: Finding[] = [];
  const words = rules.forbidden.map((word) => ({
    word,
    pattern:
      word.length >= 4
        ? new RegExp(escape(word), 'i')
        : new RegExp(`(?<![A-Za-z0-9])${escape(word)}(?![A-Za-z0-9])`, 'i'),
  }));
  const ids = rules.ids.map((id) => ({
    id,
    pattern: new RegExp(`(?<![\\w-])${escape(id)}(?![\\w-]|\\.\\d)`),
  }));
  text.split('\n').forEach((content, index) => {
    const line = index + 1;
    const add = (rule: Rule, match: string, certain: boolean) =>
      findings.push({ rule, where, line, match, text: content.trim().slice(0, 200), certain });
    for (const { word, pattern } of words)
      if (pattern.test(content)) add('forbidden-word', word, true);
    const known = new Set<string>();
    for (const { id, pattern } of ids) {
      if (pattern.test(content)) {
        known.add(id);
        add('requirement-id', id, true);
      }
    }
    if (rules.idLike) {
      for (const token of idLikeTokens(content)) {
        if (!known.has(token)) add('requirement-id', token, false);
      }
    }
    for (const path of rules.privatePaths) {
      if (path !== '' && content.includes(path)) add('private-path', path, true);
    }
  });
  return findings;
}

// ---------------------------------------------------------------------------
// UI texts

/** Texts in the markup of a Svelte component that may be written out
 * instead of taken from the catalogues (`ui/src/lib/i18n/`): text between
 * tags and the attributes people read (`title`, `placeholder`,
 * `aria-label`, `alt`, `label`), with three letters or more and no `{…}`.
 * The script and style blocks and comments are left out. Possible
 * findings: a name of a brand or a unit is fine. */
export function svelteTexts(where: string, source: string): Finding[] {
  // Blank out what is not markup, keeping the lines.
  const blank = (match: string) => match.replace(/[^\n]/g, ' ');
  const markup = source
    .replace(/<script[\s\S]*?<\/script>/g, blank)
    .replace(/<style[\s\S]*?<\/style>/g, blank)
    .replace(/<!--[\s\S]*?-->/g, blank);
  const findings: Finding[] = [];
  const lines = source.split('\n');
  const lineAt = (offset: number) => markup.slice(0, offset).split('\n').length;
  const letters = /[A-Za-zÄÖÜäöüß]{3,}/;
  const add = (offset: number, match: string) => {
    const line = lineAt(offset);
    findings.push({
      rule: 'ui-text',
      where,
      line,
      match,
      text: (lines[line - 1] ?? '').trim().slice(0, 200),
      certain: false,
    });
  };
  for (const match of markup.matchAll(/>([^<>{}]+)</g)) {
    const text = match[1].trim();
    if (letters.test(text) && !/^&[a-z]+;$/.test(text)) add(match.index + 1, text);
  }
  for (const match of markup.matchAll(/\s(title|placeholder|aria-label|alt|label)="([^"{}]*)"/g)) {
    if (letters.test(match[2])) add(match.index, `${match[1]}="${match[2]}"`);
  }
  return findings;
}

// ---------------------------------------------------------------------------
// The report

/** Whether any finding is certain: the check then fails. */
export const failed = (findings: readonly Finding[]) => findings.some((f) => f.certain);

const ruleNames: Record<Rule, string> = {
  'forbidden-word': 'Forbidden words',
  'requirement-id': 'Requirement IDs',
  'private-path': 'Private paths',
  'ui-text': 'UI texts maybe not translated',
};

/** The findings as Markdown, by rule; the forbidden words themselves are
 * named only by their position in the list, so the report can be passed
 * on. */
export function reportMarkdown(findings: readonly Finding[], forbidden: readonly string[]): string {
  const lines = [
    '# Rule check',
    '',
    `Result: **${failed(findings) ? 'FAILED' : 'passed'}** (${findings.filter((f) => f.certain).length} certain, ${findings.filter((f) => !f.certain).length} to judge)`,
    '',
  ];
  for (const rule of Object.keys(ruleNames) as Rule[]) {
    const of = findings.filter((f) => f.rule === rule);
    lines.push(`## ${ruleNames[rule]} (${of.length})`, '');
    if (of.length === 0) {
      lines.push('None.', '');
      continue;
    }
    lines.push('| Where | Line | Found | Certain | Text |', '|---|---|---|---|---|');
    for (const f of of) {
      const shown =
        f.rule === 'forbidden-word'
          ? `word ${forbidden.indexOf(f.match) + 1} of the list`
          : f.match;
      const text = f.rule === 'forbidden-word' ? '(not shown)' : f.text.replaceAll('|', '\\|');
      lines.push(
        `| ${f.where} | ${f.line} | ${shown.replaceAll('|', '\\|')} | ${f.certain ? 'yes' : 'judge'} | ${text} |`,
      );
    }
    lines.push('');
  }
  return lines.join('\n');
}
