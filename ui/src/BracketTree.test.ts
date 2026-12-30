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

describe('the bracket on an upright phone', () => {
  const source = readFileSync(new URL('./BracketTree.svelte', import.meta.url), 'utf8');
  const phone = source.split('@media (orientation: portrait) and (max-width: 640px)')[1] ?? '';

  it('applies to the bracket on a screen of its own, not in a field of a layout', () => {
    expect(readFileSync(new URL('./views/BracketScreen.svelte', import.meta.url), 'utf8')).toMatch(
      /<BracketTree [^>]*\bscrolls\b/,
    );
    expect(html(side(4, 'Sofia Novak', 12, 71_312))).not.toMatch(/class="[^"]*\bscrolls\b/);
  });

  it('breaks a long name instead of cutting it off', () => {
    expect(phone).toMatch(/\.scrolls \.name \{[^}]*white-space: normal;/);
  });

  it('puts the figures below the name where a duel is narrow', () => {
    expect(phone).toMatch(/@container[^{]*\{[^}]*\.figures \{[^}]*grid-column: 1 \/ -1;/);
  });
});
