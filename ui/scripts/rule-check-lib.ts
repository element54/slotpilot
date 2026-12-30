// The pure parts of the rule check (`rule-check.ts`): the patterns it looks
// for and how it finds them in a text. Tested with Vitest
// (`rule-check-lib.test.ts`). The private paths come from outside the
// repository, never from here.

import { relative } from 'node:path';

// ---------------------------------------------------------------------------
// Arguments

export interface RuleCheckArgs {
  /** The tag the commit messages and changed UI files are taken since;
   * the last tag if missing. */
  since: string | null;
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
  --notes <folder>    the notes folder whose file names are requirement IDs (e.g. tasks/XQ-12.md);
                      its path counts as private
  --private <path>    one more private path (a file or folder outside the repository); repeatable
  --json <file>       also write the findings as JSON`;

export function parseArgs(argv: readonly string[]): RuleCheckArgs {
  const args: RuleCheckArgs = {
    since: null,
    notes: null,
    private: [],
    json: null,
  };
  const valued = {
    '--since': 'since',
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
// Findings

export type Rule = 'requirement-id' | 'private-path' | 'ui-text';

export interface Finding {
  rule: Rule;
  /** A file of the repository, or `commit <hash>`. */
  where: string;
  line: number;
  /** What was found. */
  match: string;
  /** The line, cut to 200 characters. */
  text: string;
  /** Certain (an ID of the notes, a private path) or only
   * possible (an ID-like token, a text that may not be translated): those
   * are for a person to judge. */
  certain: boolean;
}

export interface Rules {
  /** The requirement IDs known from the notes. */
  ids: readonly string[];
  /** Paths that point at private things, given from outside: the notes
   * folder, the home folder, the paths given, each also as seen from the
   * repository (`../<folder>`). */
  privatePaths: readonly string[];
  /** Whether to report ID-like tokens that are not known IDs. */
  idLike: boolean;
}

/** The number of an OSRP line at the start of a line or a quoted text (event
 * `E1 IN 4 L 1734550`, reply `R7 OK`, command `C2 SET …`), which is shaped
 * like an ID without a hyphen. Only with the words of the protocol behind it,
 * so that an ID at the start of a sentence stays a finding. */
const osrpNumber =
  /(?<=(?:^\s*|["'`]))(?:E\d+(?= (?:IN \d+ [HL]|KEPT|LOST)\b)|R\d+(?= (?:OK|ERR|WAIT|CAP|PIN|LEVEL|SETTING)\b)|C\d+(?= (?:HELLO|BYE|PING|NAME|CAPS|PINS|CFG|START|OUT|IO|SETTINGS?|SET|UPDATE|RESTART)\b))/g;

/** The findings in `text` of `where` by `rules`. */
export function scan(where: string, text: string, rules: Rules): Finding[] {
  const findings: Finding[] = [];
  const ids = rules.ids.map((id) => ({
    id,
    pattern: new RegExp(`(?<![\\w-])${escape(id)}(?![\\w-]|\\.\\d)`),
  }));
  text.split('\n').forEach((content, index) => {
    const line = index + 1;
    const add = (rule: Rule, match: string, certain: boolean) =>
      findings.push({ rule, where, line, match, text: content.trim().slice(0, 200), certain });
    const known = new Set<string>();
    const withoutOsrp = content.replace(osrpNumber, '');
    for (const { id, pattern } of ids) {
      if (pattern.test(withoutOsrp)) {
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
  'requirement-id': 'Requirement IDs',
  'private-path': 'Private paths',
  'ui-text': 'UI texts maybe not translated',
};

/** The findings as Markdown, by rule. */
export function reportMarkdown(findings: readonly Finding[]): string {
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
      const text = f.text.replaceAll('|', '\\|');
      lines.push(
        `| ${f.where} | ${f.line} | ${f.match.replaceAll('|', '\\|')} | ${f.certain ? 'yes' : 'judge'} | ${text} |`,
      );
    }
    lines.push('');
  }
  return lines.join('\n');
}
