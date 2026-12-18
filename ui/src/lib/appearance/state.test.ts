import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Appearance, Theme } from '../api';
import type { Area } from '../designValues';
import { AppearanceState, DEADLINE_MS } from './state.svelte';

const ORIGIN = 'http://race.local:8080';
const logo = (name: string) => `/api/extensions/club/files/${name}.svg?v=0123456789abcdef`;

function theme(id: string, changes: Partial<Theme> = {}): Theme {
  return {
    id,
    name: id,
    version: '1',
    builtin: false,
    light: {},
    dark: { accent: '#38bdf8' },
    fonts: {},
    logo: { light: null, dark: null },
    background: { light: null, dark: null, fit: 'cover' },
    ...changes,
  };
}

function appearance(
  revision: number,
  display: Theme | null = null,
  shown: Theme | null = null,
): Appearance {
  return {
    display,
    interface: shown,
    chosen: { display: display?.id ?? null, interface: shown?.id ?? null },
    revision,
  };
}

/** A state whose loads answer from `answers` in turn, with the styles it
 * writes per area. */
function state(...answers: (() => Promise<Appearance>)[]) {
  const styles: Partial<Record<Area, string>> = {};
  const load = vi.fn(() => (answers.shift() ?? (() => new Promise<Appearance>(() => {})))());
  const look = new AppearanceState(load, (area, css) => (styles[area] = css), ORIGIN);
  return { look, load, styles };
}

const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.useRealTimers();
});

describe('the look of the pages', () => {
  it('starts as the standard', () => {
    const { look, styles } = state();
    expect(look.themes).toEqual({ display: null, interface: null });
    expect(look.revision).toBeNull();
    expect(look.logo('display', 'dark')).toBeNull();
    expect(styles).toEqual({});
  });

  it('applies what the service says: the CSS of each area, the logos and the revision', async () => {
    const club = theme('club', { logo: { light: logo('logo'), dark: null } });
    const { look, styles } = state(() => Promise.resolve(appearance(7, club, null)));
    await look.start();
    expect(look.revision).toBe(7);
    expect(look.themes.display?.id).toBe('club');
    expect(styles.display).toContain(":root[data-area='display'][data-theme='dark']");
    expect(styles.display).toContain('--accent: #38bdf8;');
    expect(styles.interface).toBe('');
    expect(look.logo('display', 'dark')).toBe(logo('logo'));
    expect(look.logo('interface', 'dark')).toBeNull();
    expect(look.name('display')).toBe('club');
  });

  it('stays the standard when the service fails', async () => {
    const { look, styles } = state(() => Promise.reject(new Error('offline')));
    await look.start();
    expect(look.themes).toEqual({ display: null, interface: null });
    expect(look.revision).toBeNull();
    expect(styles).toEqual({});
  });

  it('opens the page as the standard when the answer is late, and applies it when it comes', async () => {
    vi.useFakeTimers();
    let answer: (value: Appearance) => void = () => {};
    const { look, styles } = state(() => new Promise((resolve) => (answer = resolve)));
    let started = false;
    void look.start().then(() => (started = true));
    await vi.advanceTimersByTimeAsync(DEADLINE_MS - 1);
    expect(started).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(started).toBe(true);
    expect(look.themes.display).toBeNull();
    expect(styles).toEqual({});
    answer(appearance(3, theme('late')));
    await vi.advanceTimersByTimeAsync(0);
    expect(look.themes.display?.id).toBe('late');
    expect(look.revision).toBe(3);
  });

  it('loads again when the revision of the status differs, also to a smaller one', async () => {
    const { look, load } = state(
      () => Promise.resolve(appearance(100, theme('first'))),
      () => Promise.resolve(appearance(5, theme('second'))),
      () => Promise.resolve(appearance(6, null)),
    );
    await look.start();
    look.follow(100);
    expect(load).toHaveBeenCalledTimes(1);
    look.follow(5);
    await settled();
    expect(load).toHaveBeenCalledTimes(2);
    expect(look.themes.display?.id).toBe('second');
    look.follow(5);
    look.follow(undefined);
    expect(load).toHaveBeenCalledTimes(2);
    look.follow(6);
    await settled();
    expect(look.themes.display).toBeNull();
    expect(look.revision).toBe(6);
  });

  it('asks once per revision while the answer is on its way, and again after a failure', async () => {
    let answer: (value: Appearance) => void = () => {};
    const { look, load } = state(
      () => new Promise((resolve) => (answer = resolve)),
      () => Promise.reject(new Error('offline')),
      () => Promise.resolve(appearance(9, theme('club'))),
    );
    look.follow(8);
    look.follow(8);
    expect(load).toHaveBeenCalledTimes(1);
    answer(appearance(8, null));
    await settled();
    look.follow(9);
    await settled();
    expect(look.revision).toBe(8);
    look.follow(9);
    await settled();
    expect(load).toHaveBeenCalledTimes(3);
    expect(look.themes.display?.id).toBe('club');
  });

  it('keeps the newest answer when an older one comes after it', async () => {
    let first: (value: Appearance) => void = () => {};
    const { look } = state(
      () => new Promise((resolve) => (first = resolve)),
      () => Promise.resolve(appearance(2, theme('newer'))),
    );
    look.follow(1);
    look.follow(2);
    await settled();
    first(appearance(1, theme('older')));
    await settled();
    expect(look.themes.display?.id).toBe('newer');
    expect(look.revision).toBe(2);
  });

  it('keeps what it shows when a later load fails', async () => {
    const { look } = state(
      () => Promise.resolve(appearance(1, theme('club'))),
      () => Promise.reject(new Error('offline')),
    );
    await look.start();
    look.follow(2);
    await settled();
    expect(look.themes.display?.id).toBe('club');
  });
});
