/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { builtinViewNames } from '../src/lib/views/viewIds.ts';

const source = readFileSync(new URL('./screenshots.ts', import.meta.url), 'utf8');

/** The race views the gallery of the handbook shows: those of
 * `galleryViews` and those with a picture of their own
 * (`race-control/design-<name>-${mode}.png`). */
function galleryNames(): string[] {
  const list = /^const galleryViews = \[([\s\S]*?)\] as const/m.exec(source)?.[1] ?? '';
  const listed = [...list.matchAll(/\[\s*'([a-z]+)',/g)].map((match) => match[1]);
  const own = [...source.matchAll(/race-control\/design-([a-z]+)-\$\{mode\}\.png/g)].map(
    (match) => match[1],
  );
  return [...listed, ...own];
}

describe('the screenshots', () => {
  it('show every race view built in, each once, in the gallery of the handbook', () => {
    const names = galleryNames();
    expect(names.length).toBeGreaterThan(1);
    expect([...names].sort()).toEqual([...builtinViewNames].sort());
  });
});
