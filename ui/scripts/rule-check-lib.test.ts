import { describe, expect, it } from 'vitest';
import {
  failed,
  idLikeTokens,
  idsFromNames,
  parseArgs,
  privateForms,
  reportMarkdown,
  scan,
  svelteTexts,
  type Rules,
} from './rule-check-lib.ts';

// Made-up IDs: the real ones never appear in the repository.
const rules: Rules = {
  ids: ['XQ-12', 'XQ7'],
  privatePaths: ['/home/someone/projects/club'],
  idLike: true,
};

describe('the arguments of the rule check', () => {
  it('take their values', () => {
    expect(parseArgs(['--since', 'v0.2.0', '--notes', '/n', '--json', '/o.json'])).toEqual({
      since: 'v0.2.0',
      notes: '/n',
      private: [],
      json: '/o.json',
    });
    expect(parseArgs(['--private', '/a', '--private', '/b']).private).toEqual(['/a', '/b']);
    expect(parseArgs([])).toEqual({
      since: null,
      notes: null,
      private: [],
      json: null,
    });
  });

  it('refuse an unknown argument and a missing value', () => {
    expect(() => parseArgs(['--fast'])).toThrow(/Unknown argument/);
    expect(() => parseArgs(['--since'])).toThrow(/needs a value/);
    expect(() => parseArgs(['--since', '--json', 'x'])).toThrow(/needs a value/);
  });
});

describe('requirement IDs', () => {
  it('come from the names of the notes', () => {
    expect(
      idsFromNames([
        'tasks/XQ-12.md',
        'tasks/XQ7.md',
        'ZZ-3 idea.md',
        'README.md',
        'UTF-8.md',
        'XQ-12.md',
      ]),
    ).toEqual(['XQ-12', 'XQ7', 'ZZ-3']);
  });

  it('are told from standards, licences and versions', () => {
    expect(
      idLikeTokens('see XQ-12 and ZZ-3, not UTF-8, SHA-256, MPL-2.0, CC-BY-4.0, RS-232'),
    ).toEqual(['XQ-12', 'ZZ-3']);
    expect(idLikeTokens('ESP32-S3 and x-1 and XQ-12a')).toEqual([]);
    expect(idLikeTokens('M-50 700, M-50 780')).toEqual(['M-50']);
  });
});

describe('the scan', () => {
  it('finds the IDs of the notes for certain and others to judge', () => {
    const found = scan(
      'README.md',
      'Done (XQ-12), see XQ7 and ZQ-7.\nXQ70 and XQ-123 are other\n',
      rules,
    );
    expect(found.map((f) => [f.match, f.line, f.certain])).toEqual([
      ['XQ-12', 1, true],
      ['XQ7', 1, true],
      ['ZQ-7', 1, false],
      ['XQ-123', 2, false],
    ]);
  });

  it('passes over the numbers of OSRP lines, not over an ID beside them', () => {
    const numbers: Rules = { ...rules, ids: ['E907', 'R907', 'C907'] };
    const matches = (text: string) =>
      scan('message.rs', text, numbers).map((f) => [f.match, f.line]);
    expect(
      matches(
        [
          'device("E907 IN 4 L 1734550"),',
          'let ok = b"R907 OK *0000\\n";',
          'let said = "R1 OK\\nC2 SET wifi_password=x\\n";',
          'E907 IN 4 H 12',
        ].join('\n'),
      ),
    ).toEqual([]);
    expect(
      matches(
        [
          'device("E907 IN 4 L 1734550"), // as E907 asks',
          '// E907: IN 4 L 12',
          'see E907 IN 4 L 12',
          '"E907 in short"',
          'E907 IN the notes',
          'R907 and "C907 is done"',
        ].join('\n'),
      ),
    ).toEqual([
      ['E907', 1],
      ['E907', 2],
      ['E907', 3],
      ['E907', 4],
      ['E907', 5],
      ['R907', 6],
      ['C907', 6],
    ]);
  });

  it('leaves out tokens like IDs when asked', () => {
    expect(scan('a.md', 'ZQ-7', { ...rules, idLike: false })).toEqual([]);
  });

  it('finds the private paths given', () => {
    const found = scan(
      'docs/x.md',
      'see ../club-notes/x\nor /home/someone/projects/club/notes\n../other is fine\n',
      { ...rules, privatePaths: ['../club-notes', '/home/someone/projects/club'] },
    );
    expect(found.map((f) => [f.line, f.match])).toEqual([
      [1, '../club-notes'],
      [2, '/home/someone/projects/club'],
    ]);
  });

  it('writes a private path also as seen from the repository, never as a folder above it', () => {
    expect(
      privateForms(
        ['/home/someone/club/notes', '/home/someone', ''],
        ['/home/someone/club/repo', '/home/someone/club/repo/.claude/worktrees/w'],
      ),
    ).toEqual(['/home/someone/club/notes', '../notes', '../../../../notes', '/home/someone']);
  });
});

describe('UI texts', () => {
  it('finds text written out in the markup, not in the script, style or comments', () => {
    const source = [
      '<script lang="ts">',
      "  const label = 'Not markup';",
      '</script>',
      '<!-- A comment -->',
      '<button title="Start the race" aria-label={t(\'x\')}>Start now</button>',
      "<p>{t('ok')}</p>",
      '<span>&nbsp;</span><b> 12 </b>',
      '<style>',
      '  p { content: "Nope"; }',
      '</style>',
    ].join('\n');
    const found = svelteTexts('ui/src/X.svelte', source);
    expect(found.map((f) => [f.line, f.match, f.certain])).toEqual([
      [5, 'Start now', false],
      [5, 'title="Start the race"', false],
    ]);
  });
});

describe('the report', () => {
  it('fails on a certain finding and lists them all by rule', () => {
    const found = scan('a.rs', 'XQ-12\nZQ-7\n', rules);
    expect(failed(found)).toBe(true);
    expect(failed(found.filter((f) => !f.certain))).toBe(false);
    const page = reportMarkdown(found);
    expect(page).toContain('Result: **FAILED** (1 certain, 1 to judge)');
    expect(page).toContain('| a.rs | 1 | XQ-12 | yes | XQ-12 |');
    expect(page).toContain('| a.rs | 2 | ZQ-7 | judge | ZQ-7 |');
  });
});
