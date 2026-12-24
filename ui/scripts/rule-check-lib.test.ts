/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  failed,
  forbiddenIn,
  idLikeTokens,
  idsFromNames,
  importFormatFile,
  importNamePaths,
  importProgramName,
  parseArgs,
  parseWordList,
  privateForms,
  reportMarkdown,
  scan,
  svelteTexts,
  type Rules,
} from './rule-check-lib.ts';

// Made-up words and IDs: the real ones never appear in the repository.
const rules: Rules = {
  forbidden: ['Zorblax', 'QX'],
  ids: ['XQ-12', 'XQ7'],
  privatePaths: ['/home/someone/projects/club'],
  idLike: true,
};

describe('the arguments of the rule check', () => {
  it('take their values', () => {
    expect(
      parseArgs(['--since', 'v0.2.0', '--forbidden', '/w', '--notes', '/n', '--json', '/o.json']),
    ).toEqual({ since: 'v0.2.0', forbidden: '/w', notes: '/n', private: [], json: '/o.json' });
    expect(parseArgs(['--private', '/a', '--private', '/b']).private).toEqual(['/a', '/b']);
    expect(parseArgs([])).toEqual({
      since: null,
      forbidden: null,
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

  it('read a word list by lines or commas, without comments', () => {
    expect(parseWordList('# the words\nZorblax\n\n  QX , Other\n')).toEqual([
      'Zorblax',
      'QX',
      'Other',
    ]);
  });

  it('leave out comment lines with commas and empty words', () => {
    expect(parseWordList('# names, spellings\n  # x, y\nZorblax,\nQX,, Other,\n,\n')).toEqual([
      'Zorblax',
      'QX',
      'Other',
    ]);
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
  it('finds forbidden words, in identifiers too, short ones only alone', () => {
    const found = scan('a.rs', 'let zorblaxPort = 1;\nQX here\nQXT not\n', rules);
    expect(found.map((f) => [f.rule, f.line, f.match, f.certain])).toEqual([
      ['forbidden-word', 1, 'Zorblax', true],
      ['forbidden-word', 2, 'QX', true],
    ]);
  });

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

describe('the exception for the data import', () => {
  const words = ['Zorblax Pro', 'Zorblax-Pro', 'ZorblaxPro', 'ZorblaxV3', 'QX'];
  const paths = ['import/format.rs'];
  const source = `Format { id: "zp", name: "Zorblax-Pro (SQLite)" }`;

  it('takes the name from the file of the format', () => {
    expect(importProgramName(source)).toBe('Zorblax-Pro');
    expect(importProgramName('name: "cpv", folder: "Data"')).toBeNull();
    const file = fileURLToPath(new URL(`../../${importFormatFile}`, import.meta.url));
    expect(importProgramName(readFileSync(file, 'utf8'))).not.toBeNull();
  });

  it('allows only the name of the program, and only on the paths listed', () => {
    const allowed = forbiddenIn('import/format.rs', words, 'Zorblax-Pro', paths);
    expect(allowed).toEqual(['ZorblaxV3', 'QX']);
    for (const where of ['import/format.rs.md', 'import/other.rs', 'README.md', 'commit abc']) {
      expect(forbiddenIn(where, words, 'Zorblax-Pro', paths)).toEqual(words);
    }
    expect(forbiddenIn('import/format.rs', words, null, paths)).toEqual(words);
  });

  it('lists files, never folders', () => {
    for (const path of importNamePaths) expect(path).toMatch(/[^/]\.(rs|ts|svelte|md)$/);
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
  it('fails on a certain finding and keeps the forbidden words out of the page', () => {
    const found = scan('a.rs', 'Zorblax\nZQ-7\n', rules);
    expect(failed(found)).toBe(true);
    expect(failed(found.filter((f) => !f.certain))).toBe(false);
    const page = reportMarkdown(found, rules.forbidden);
    expect(page).toContain('Result: **FAILED** (1 certain, 1 to judge)');
    expect(page).toContain('| a.rs | 1 | word 1 of the list | yes | (not shown) |');
    expect(page).toContain('| a.rs | 2 | ZQ-7 | judge | ZQ-7 |');
    expect(page).not.toContain('Zorblax');
  });
});
