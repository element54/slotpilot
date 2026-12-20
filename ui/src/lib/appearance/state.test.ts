import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiError, type Appearance, type Theme } from '../api';
import type { Area } from '../designValues';
import { AppearanceState, DEADLINE_MS, writeStyle, type StyleDocument } from './state.svelte';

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
 * writes per area; its loads of a single theme answer from `themes`. */
function state(...answers: (() => Promise<Appearance>)[]) {
  const styles: Partial<Record<Area, string>> = {};
  const load = vi.fn(() => (answers.shift() ?? (() => new Promise<Appearance>(() => {})))());
  const themes: (() => Promise<Theme>)[] = [];
  const loadTheme = vi.fn((id: string) =>
    (themes.shift() ?? (() => Promise.reject(new ApiError('unknown_theme'))))(),
  );
  const look = new AppearanceState(
    load,
    (area, css) => (styles[area] = css),
    ORIGIN,
    (id) => loadTheme(id),
  );
  return { look, load, loadTheme, themes, styles };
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

describe("a display's own theme", () => {
  const accent = (colour: string) => `--accent: ${colour};`;
  const own = (id: string, colour: string) => theme(id, { dark: { accent: colour } });

  it("replaces only the display: the interface keeps the installation's", async () => {
    const { look, loadTheme, themes, styles } = state(() =>
      Promise.resolve(appearance(1, own('club', '#111111'), own('office', '#222222'))),
    );
    themes.push(() => Promise.resolve(own('slotpilot-scanner', '#ff0000')));
    await Promise.all([look.start(), look.showOwnTheme('slotpilot-scanner')]);
    expect(loadTheme).toHaveBeenCalledWith('slotpilot-scanner');
    expect(styles.display).toContain(accent('#ff0000'));
    expect(styles.interface).toContain(accent('#222222'));
    expect(look.themes.display?.id).toBe('slotpilot-scanner');
    expect(look.themes.interface?.id).toBe('office');
  });

  it("keeps it when the installation's choice changes, and loads it again with the revision", async () => {
    const { look, loadTheme, themes, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'))),
      () => Promise.resolve(appearance(2, own('other', '#333333'))),
    );
    themes.push(
      () => Promise.resolve(own('mine', '#ff0000')),
      () => Promise.resolve(own('mine', '#00ff00')),
    );
    await look.showOwnTheme('mine');
    await look.start();
    expect(styles.display).toContain(accent('#ff0000'));
    look.follow(2);
    await settled();
    expect(loadTheme).toHaveBeenCalledTimes(2);
    expect(look.revision).toBe(2);
    expect(styles.display).toContain(accent('#00ff00'));
    expect(styles.display).not.toContain(accent('#333333'));
    expect(look.themes.display?.id).toBe('mine');
  });

  it("falls back to the installation's when there is no such theme, as for an old link's theme=dark", async () => {
    const info = vi.spyOn(console, 'info').mockImplementation(() => {});
    const { look, loadTheme, styles } = state(() =>
      Promise.resolve(appearance(1, own('club', '#111111'))),
    );
    await Promise.all([look.start(), look.showOwnTheme('dark')]);
    expect(loadTheme).toHaveBeenCalledWith('dark');
    expect(styles.display).toContain(accent('#111111'));
    expect(look.themes.display?.id).toBe('club');
    expect(info).toHaveBeenCalledWith(expect.stringContaining('"dark"'));
    info.mockRestore();
  });

  it("falls back to the installation's when the theme has a problem, or is deleted later", async () => {
    vi.spyOn(console, 'info').mockImplementation(() => {});
    const { look, themes, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'))),
      () => Promise.resolve(appearance(2, own('club', '#111111'))),
    );
    themes.push(() => Promise.resolve(own('mine', '#ff0000')));
    await Promise.all([look.start(), look.showOwnTheme('mine')]);
    expect(styles.display).toContain(accent('#ff0000'));
    themes.push(() => Promise.reject(new ApiError('theme_unusable')));
    look.follow(2);
    await settled();
    expect(styles.display).toContain(accent('#111111'));
    expect(look.themes.display?.id).toBe('club');
    vi.restoreAllMocks();
  });

  it("falls back to the installation's when the theme's package is deleted while it shows", async () => {
    // As a preset whose theme was a package's: the delete raises the revision.
    vi.spyOn(console, 'info').mockImplementation(() => {});
    const { look, loadTheme, themes, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'))),
      () => Promise.resolve(appearance(2, own('club', '#111111'))),
    );
    themes.push(() => Promise.resolve(own('gone/theme', '#ff0000')));
    await Promise.all([look.start(), look.showOwnTheme('gone/theme')]);
    expect(styles.display).toContain(accent('#ff0000'));
    themes.push(() => Promise.reject(new ApiError('unknown_theme')));
    look.follow(2);
    await settled();
    expect(loadTheme).toHaveBeenLastCalledWith('gone/theme');
    expect(styles.display).toContain(accent('#111111'));
    expect(look.themes.display?.id).toBe('club');
    vi.restoreAllMocks();
  });

  it('keeps what it shows when the service does not answer', async () => {
    const { look, themes, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'))),
      () => Promise.resolve(appearance(2, own('club', '#111111'))),
    );
    themes.push(() => Promise.resolve(own('mine', '#ff0000')));
    await Promise.all([look.start(), look.showOwnTheme('mine')]);
    themes.push(() => Promise.reject(new ApiError('network')));
    look.follow(2);
    await settled();
    expect(styles.display).toContain(accent('#ff0000'));
  });

  it('shows the standard for theme=standard, without asking the service', async () => {
    const { look, loadTheme, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'))),
      () => Promise.resolve(appearance(2, own('other', '#333333'))),
    );
    await Promise.all([look.start(), look.showOwnTheme('standard')]);
    look.follow(2);
    await settled();
    expect(look.revision).toBe(2);
    expect(loadTheme).not.toHaveBeenCalled();
    expect(styles.display).toBe('');
    expect(look.themes.display).toBeNull();
    expect(look.logo('display', 'dark')).toBeNull();
  });

  it('opens the page after the deadline when the theme is late, and shows it when it comes', async () => {
    vi.useFakeTimers();
    let answer: (value: Theme) => void = () => {};
    const { look, themes, styles } = state();
    themes.push(() => new Promise((resolve) => (answer = resolve)));
    let shown = false;
    void look.showOwnTheme('late').then(() => (shown = true));
    await vi.advanceTimersByTimeAsync(DEADLINE_MS - 1);
    expect(shown).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(shown).toBe(true);
    expect(styles.display).toBeUndefined();
    answer(own('late', '#ff0000'));
    await vi.advanceTimersByTimeAsync(0);
    expect(styles.display).toContain(accent('#ff0000'));
  });

  it('asks once for the same theme', async () => {
    const { look, loadTheme, themes } = state();
    themes.push(() => Promise.resolve(own('mine', '#ff0000')));
    await look.showOwnTheme('mine');
    await look.showOwnTheme('mine');
    expect(loadTheme).toHaveBeenCalledTimes(1);
  });
});

describe("a preview's theme", () => {
  const accent = (colour: string) => `--accent: ${colour};`;
  const own = (id: string, colour: string) => theme(id, { dark: { accent: colour } });
  const blob = `blob:${ORIGIN}/6f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f`;

  it('shows a theme sent to the frame in its area, a draft with its files not saved yet', async () => {
    const { look, styles } = state(() =>
      Promise.resolve(appearance(1, own('club', '#111111'), own('office', '#222222'))),
    );
    await look.start();
    const draft = theme('draft', {
      dark: { accent: '#ff0000' },
      logo: { light: blob, dark: null },
    });
    look.showPreview('interface', draft);
    expect(styles.interface).toContain(accent('#ff0000'));
    expect(styles.display).toContain(accent('#111111'));
    expect(look.themes.interface?.id).toBe('draft');
    expect(look.logo('interface', 'dark')).toBe(blob);
    expect(look.previews).toBe(1);
    look.showPreview('interface', null);
    expect(styles.interface).toBe('');
    expect(look.themes.interface).toBeNull();
    expect(look.previews).toBe(2);
  });

  it("keeps it when the look or the display's own theme loads again", async () => {
    const { look, themes, styles } = state(
      () => Promise.resolve(appearance(1, own('club', '#111111'), own('office', '#222222'))),
      () => Promise.resolve(appearance(2, own('other', '#333333'), own('else', '#444444'))),
    );
    themes.push(
      () => Promise.resolve(own('mine', '#555555')),
      () => Promise.resolve(own('mine', '#666666')),
    );
    await Promise.all([look.start(), look.showOwnTheme('mine')]);
    look.showPreview('display', own('draft', '#ff0000'));
    look.showPreview('interface', own('page', '#00ff00'));
    look.follow(2);
    await settled();
    expect(look.revision).toBe(2);
    expect(styles.display).toContain(accent('#ff0000'));
    expect(styles.interface).toContain(accent('#00ff00'));
    expect(look.themes).toMatchObject({ display: { id: 'draft' }, interface: { id: 'page' } });
  });
});

describe('the styles of the look', () => {
  /** A document head with the styles written into it. */
  function page() {
    const styles: { id: string; textContent: string; attributes: Record<string, string> }[] = [];
    const doc = {
      getElementById: (id: string) => styles.find((style) => style.id === id) ?? null,
      createElement: () => {
        const style = {
          id: '',
          textContent: '',
          attributes: {} as Record<string, string>,
          setAttribute(name: string, value: string) {
            this.attributes[name] = value;
          },
        };
        return style;
      },
      head: { append: (style: (typeof styles)[number]) => styles.push(style) },
    };
    return { doc: doc as unknown as StyleDocument, styles };
  }

  it('apply to the screen only, so a theme never prints', () => {
    const { doc, styles } = page();
    writeStyle('interface', ':root { --accent: #ff0000; }', doc);
    writeStyle('display', ':root { --accent: #00ff00; }', doc);
    expect(styles).toEqual([
      expect.objectContaining({
        id: 'appearance-interface',
        textContent: ':root { --accent: #ff0000; }',
        attributes: { media: 'screen' },
      }),
      expect.objectContaining({
        id: 'appearance-display',
        textContent: ':root { --accent: #00ff00; }',
        attributes: { media: 'screen' },
      }),
    ]);
  });

  it('replace the last CSS of the area, still for the screen only', () => {
    const { doc, styles } = page();
    writeStyle('interface', ':root { --accent: #ff0000; }', doc);
    writeStyle('interface', '', doc);
    expect(styles).toEqual([
      expect.objectContaining({
        id: 'appearance-interface',
        textContent: '',
        attributes: { media: 'screen' },
      }),
    ]);
  });
});
