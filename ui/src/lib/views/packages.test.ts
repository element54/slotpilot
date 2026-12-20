import { afterEach, describe, expect, it, vi } from 'vitest';
import type { LayoutDetail, ViewPackages } from '../api';
import { starterLayout } from '../blockLayouts/format';
import { registerPackageEntries, viewEntry } from './directory';
import { PACKAGES_DEADLINE_MS, PACKAGES_RETRY_MS, ViewPackagesState } from './packages.svelte';
import { viewModule } from '../../views/builtinViews';

/** A layout of a package as `GET /api/views` gives it. */
const layoutDetail = (id: string, name = 'Club TV') =>
  ({
    id,
    name,
    version: '1.0.0',
    enabled: true,
    layout: starterLayout(),
    files: {},
  }) as LayoutDetail;
const packages = (revision: number, ...layouts: LayoutDetail[]): ViewPackages => ({
  revision,
  layouts,
  plugins: [],
});

/** A state whose loads answer from `answers` in turn (then never), putting
 * what comes into the directory. */
function state(...answers: (() => Promise<ViewPackages>)[]) {
  const load = vi.fn(() => (answers.shift() ?? (() => new Promise<ViewPackages>(() => {})))());
  return { views: new ViewPackagesState(load), load };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.useRealTimers();
  registerPackageEntries({ layouts: [] });
});

describe('the views of packages', () => {
  it('are not loaded until the first load has come', async () => {
    const { views } = state(() => Promise.resolve(packages(7, layoutDetail('club-tv'))));
    expect(views.loaded).toBe(false);
    expect(viewEntry('club-tv')).toBeNull();
    await views.start();
    expect(views.loaded).toBe(true);
    expect(views.revision).toBe(7);
    expect(viewEntry('club-tv')!.kind).toBe('layout');
  });

  it('open the page after the deadline without them, and come in when they do', async () => {
    vi.useFakeTimers();
    let answer: (value: ViewPackages) => void = () => {};
    const { views } = state(() => new Promise((resolve) => (answer = resolve)));
    let started = false;
    void views.start().then(() => (started = true));
    await vi.advanceTimersByTimeAsync(PACKAGES_DEADLINE_MS);
    expect(started).toBe(true);
    expect(views.loaded).toBe(false);
    answer(packages(3, layoutDetail('club-tv')));
    await vi.advanceTimersByTimeAsync(0);
    expect(views.loaded).toBe(true);
    expect(viewEntry('club-tv')).not.toBeNull();
  });

  it('stay not loaded when the service does not answer', async () => {
    const { views } = state(() => Promise.reject(new Error('offline')));
    await views.start();
    expect(views.loaded).toBe(false);
  });

  it('load again for a new revision of the status, once, also a smaller one', async () => {
    const { views, load } = state(
      () => Promise.resolve(packages(5, layoutDetail('club-tv'))),
      () => Promise.resolve(packages(6, layoutDetail('board', 'Board'))),
      () => Promise.resolve(packages(2)),
    );
    await views.start();
    views.follow(5);
    views.follow(null);
    views.follow(undefined);
    expect(load).toHaveBeenCalledTimes(1);
    views.follow(6);
    views.follow(6);
    await settled();
    expect(load).toHaveBeenCalledTimes(2);
    expect(views.revision).toBe(6);
    expect(viewEntry('club-tv')).toBeNull();
    expect(viewEntry('board')).not.toBeNull();
    views.follow(2);
    await settled();
    expect(views.revision).toBe(2);
    expect(viewEntry('board')).toBeNull();
  });

  it('try a revision again after its load failed', async () => {
    const { views, load } = state(
      () => Promise.reject(new Error('offline')),
      () => Promise.resolve(packages(4, layoutDetail('club-tv'))),
    );
    views.follow(4);
    await settled();
    expect(views.loaded).toBe(false);
    views.follow(4);
    await settled();
    expect(load).toHaveBeenCalledTimes(2);
    expect(views.revision).toBe(4);
  });

  it('try again after a while when a load failed, without a new status', async () => {
    vi.useFakeTimers();
    const { views, load } = state(
      () => Promise.reject(new Error('offline')),
      () => Promise.reject(new Error('offline')),
      () => Promise.resolve(packages(4, layoutDetail('club-tv'))),
    );
    views.follow(4);
    await vi.advanceTimersByTimeAsync(PACKAGES_RETRY_MS - 1);
    expect(load).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(load).toHaveBeenCalledTimes(2);
    expect(views.loaded).toBe(false);
    await vi.advanceTimersByTimeAsync(PACKAGES_RETRY_MS);
    expect(load).toHaveBeenCalledTimes(3);
    expect(views.revision).toBe(4);
    expect(viewEntry('club-tv')).not.toBeNull();
    await vi.advanceTimersByTimeAsync(10 * PACKAGES_RETRY_MS);
    expect(load).toHaveBeenCalledTimes(3);
  });

  it('try again after a while when a load gave another revision than the status', async () => {
    vi.useFakeTimers();
    const { views, load } = state(
      () => Promise.resolve(packages(3)),
      () => Promise.resolve(packages(4, layoutDetail('club-tv'))),
    );
    views.follow(4);
    await vi.advanceTimersByTimeAsync(0);
    expect(views.revision).toBe(3);
    await vi.advanceTimersByTimeAsync(PACKAGES_RETRY_MS);
    expect(load).toHaveBeenCalledTimes(2);
    expect(views.revision).toBe(4);
  });

  it('try again only for the newest revision of the status', async () => {
    vi.useFakeTimers();
    const { views, load } = state(() => Promise.reject(new Error('offline')));
    views.follow(4);
    await vi.advanceTimersByTimeAsync(0);
    views.follow(5);
    expect(load).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(10 * PACKAGES_RETRY_MS);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('keep a later load when an earlier one comes after it', async () => {
    let first: (value: ViewPackages) => void = () => {};
    const { views } = state(
      () => new Promise((resolve) => (first = resolve)),
      () => Promise.resolve(packages(9, layoutDetail('fresh'))),
    );
    views.follow(8);
    views.follow(9);
    await settled();
    first(packages(8, layoutDetail('old')));
    await settled();
    expect(views.revision).toBe(9);
    expect(viewEntry('old')).toBeNull();
    expect(viewEntry('fresh')).not.toBeNull();
  });

  it('swap the view shown when a new revision changes its layout', async () => {
    const changed = layoutDetail('club-tv');
    changed.layout.variants.wide.gap = 4;
    const { views } = state(
      () => Promise.resolve(packages(1, layoutDetail('club-tv'))),
      () => Promise.resolve(packages(2, changed)),
    );
    await views.start();
    const before = viewEntry('club-tv')!;
    const shown = viewModule(before);
    expect(shown).not.toBeNull();
    expect(viewModule(before)).toBe(shown);
    views.follow(2);
    await settled();
    const after = viewEntry('club-tv')!;
    expect(after.layoutPackage!.layout.variants.wide.gap).toBe(4);
    expect(viewModule(after)).not.toBe(shown);
  });
});
