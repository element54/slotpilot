import { describe, expect, it, vi } from 'vitest';
import type { Preset } from './api';
import { MenuPresetsState } from './menuPresets.svelte';

const preset = (slug: string, name: string, inMenu = true): Preset => ({
  slug,
  name,
  settings: {},
  in_menu: inMenu,
});

/** A state whose loads answer from `answers` in turn (then never). */
function state(...answers: (() => Promise<Preset[]>)[]) {
  const load = vi.fn(() => (answers.shift() ?? (() => new Promise<Preset[]>(() => {})))());
  return { presets: new MenuPresetsState(load), load };
}

const slugs = (presets: MenuPresetsState) => presets.shown.map((preset) => preset.slug);
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

describe('the presets of the menu', () => {
  it('are those marked for it, sorted by name ignoring case, then by slug', () => {
    const { presets } = state();
    presets.put([
      preset('tv-2', 'TV'),
      preset('tower', 'tower'),
      preset('phone', 'Phone', false),
      preset('tv', 'TV'),
      preset('big', 'Big screen'),
    ]);
    expect(slugs(presets)).toEqual(['big', 'tower', 'tv', 'tv-2']);
    // Every preset is there too, for the choice after the start.
    expect(presets.all).toHaveLength(5);
  });

  it('load for each new revision of the status, once, also a smaller one', async () => {
    const { presets, load } = state(
      () => Promise.resolve([preset('tv', 'TV')]),
      () => Promise.resolve([preset('hall', 'Hall')]),
    );
    presets.follow(null);
    presets.follow(undefined);
    expect(load).not.toHaveBeenCalled();
    presets.follow(5);
    presets.follow(5);
    await settled();
    expect(load).toHaveBeenCalledTimes(1);
    expect(slugs(presets)).toEqual(['tv']);
    presets.follow(2);
    await settled();
    expect(load).toHaveBeenCalledTimes(2);
    expect(slugs(presets)).toEqual(['hall']);
  });

  it('try again with the next status after a load that failed, keeping what they had', async () => {
    const { presets, load } = state(
      () => Promise.resolve([preset('tv', 'TV')]),
      () => Promise.reject(new Error('offline')),
      () => Promise.resolve([preset('hall', 'Hall')]),
    );
    presets.follow(1);
    // Not known yet, rather than none.
    expect(presets.loaded).toBe(false);
    await settled();
    expect(presets.loaded).toBe(true);
    presets.follow(2);
    await settled();
    expect(slugs(presets)).toEqual(['tv']);
    presets.follow(2);
    await settled();
    expect(load).toHaveBeenCalledTimes(3);
    expect(slugs(presets)).toEqual(['hall']);
  });

  it('drop a load answered after presets put in later', async () => {
    let answer: (presets: Preset[]) => void = () => {};
    const { presets } = state(() => new Promise((resolve) => (answer = resolve)));
    presets.follow(1);
    presets.put([preset('hall', 'Hall')]);
    answer([preset('tv', 'TV')]);
    await settled();
    expect(slugs(presets)).toEqual(['hall']);
  });
});
