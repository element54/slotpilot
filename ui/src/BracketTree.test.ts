/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { render } from 'svelte/server';
import { describe, expect, it } from 'vitest';
import BracketTree from './BracketTree.svelte';
import type { BracketColumn, BracketSide } from './lib/bracket';
import { translate, type MessageKey, type Params } from './lib/i18n';

const t = (key: MessageKey, params?: Params) => translate('en', key, params);

const side = (seed: number, name: string, laps: number | null, timeMs: number | null) =>
  ({
    kind: 'entrant',
    driver: seed,
    name,
    seed,
    laps,
    timeMs,
    disqualified: false,
    won: false,
  }) satisfies BracketSide;

/** A bracket of one duel, under way, as a display shows it. */
function html(...sides: BracketSide[]): string {
  const columns: BracketColumn[] = [
    {
      title: { key: 'bracket.final', params: {} },
      duels: [{ index: 0, round: 0, thirdPlace: false, sides, status: 'driving', run: 1 }],
    },
  ];
  return render(BracketTree, { props: { columns, display: true, t } }).body;
}

/** The text of `body` without its tags. */
const text = (body: string) =>
  body
    .replace(/<[^>]*>/g, '')
    .replace(/\s+/g, ' ')
    .trim();

/** The text of each element of the class `name`. */
const texts = (body: string, name: string) =>
  [...body.matchAll(new RegExp(`<span class="[^"]*\\b${name}\\b[^"]*">([^<]*)</span>`, 'g'))].map(
    (found) => text(found[1]),
  );

describe('a duel under way', () => {
  const body = html(side(4, 'Sofia Novak', 12, 71_312), side(5, 'Mia Lindqvist', 0, null));

  it('says who drives, their laps and their time', () => {
    expect(text(body)).toContain('4 Sofia Novak 12 · 1:11.312');
    expect(text(body)).toContain('5 Mia Lindqvist 0 · –');
  });

  it('has the time in an element of its own, which a narrow duel leaves out', () => {
    expect(texts(body, 'time')).toEqual(['· 1:11.312', '· –']);
  });
});

describe('the room in a duel', () => {
  const source = readFileSync(new URL('./BracketTree.svelte', import.meta.url), 'utf8');
  /** The rules of duels narrower than their names and figures need. */
  const narrow = source.split('@container duel (width < 16em)')[1] ?? '';

  it('goes to the name first, then the laps, and the time only where it fits', () => {
    expect(source).toMatch(
      /\.duel \{[^}]*grid-template-columns: var\(--seed\) minmax\(0, max-content\) minmax\([^)]*, 1fr\);/,
    );
    expect(source).toMatch(/\.figures \{[^}]*flex-wrap: wrap;[^}]*height: 1lh;/);
  });

  it('breaks a name and puts the figures below it where a duel is narrow', () => {
    expect(narrow).toMatch(/\.name \{[^}]*white-space: normal;/);
    expect(narrow).toMatch(/\.figures \{[^}]*grid-column: 1 \/ -1;/);
  });

  it('is narrow by its own width, on every page and in a screen that may scroll', () => {
    expect(source).toMatch(/\.duel \{[^}]*container: duel \/ inline-size;/);
    expect(readFileSync(new URL('./views/BracketScreen.svelte', import.meta.url), 'utf8')).toMatch(
      /<BracketTree [^>]*\bscrolls\b/,
    );
    expect(html(side(4, 'Sofia Novak', 12, 71_312))).not.toMatch(/class="[^"]*\bscrolls\b/);
  });
});

describe('a display', () => {
  it('sizes nothing inside a duel by --v, which the block measures by the nearest container', () => {
    const source = readFileSync(new URL('./BracketTree.svelte', import.meta.url), 'utf8');
    const inside = [
      ...source.matchAll(/\.(?:seed|name|figures|time|badge|side|duel-title)[^{}]*\{([^}]*)\}/g),
    ];
    expect(inside.length).toBeGreaterThan(8);
    expect(inside.filter(([, body]) => body.includes('--v)'))).toEqual([]);
  });

  const rounds = (duels: number) => {
    const sides = [side(4, 'Sofia Novak', 12, 71_312), side(5, 'Mia Lindqvist', 0, null)];
    const columns: BracketColumn[] = [
      {
        title: { key: 'bracket.final', params: {} },
        duels: Array.from({ length: duels }, (_, index) => ({
          index,
          round: 0,
          thirdPlace: false,
          sides,
          status: 'planned',
          run: null,
        })),
      },
    ];
    return render(BracketTree, { props: { columns, display: true, t } }).body;
  };

  it('sets a round of more than four duels tighter, to have them all in sight', () => {
    expect(rounds(4)).not.toMatch(/class="[^"]*\bdense\b/);
    expect(rounds(5)).toMatch(/class="[^"]*\bdense\b/);
    expect(rounds(8)).toContain('--rows: 8');
  });
});

describe('on paper', () => {
  const source = readFileSync(new URL('./BracketTree.svelte', import.meta.url), 'utf8');
  const print = source.split('@media print')[1]?.split('\n  }\n')[0] ?? '';

  it('keeps all rounds side by side and the bracket on one page if it fits', () => {
    // Wrapped, a round after a page break was printed over the one before it.
    expect(print).not.toContain('flex-wrap: wrap');
    expect(print).toMatch(/\.bracket \{[^}]*break-inside: avoid;/);
    expect(print).toMatch(/\.round \{[^}]*flex: 1 1 0;[^}]*min-width: 0;/);
  });

  it('puts the rounds of a bracket longer than a page one below the other', () => {
    expect(print).toMatch(/\.long \{[^}]*display: block;/);
  });
});
