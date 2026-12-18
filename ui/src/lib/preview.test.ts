import { afterEach, describe, expect, it, vi } from 'vitest';
import type { PreviewSample, Theme } from './api';
import {
  isReady,
  listenForThemes,
  PREVIEW_READY,
  PREVIEW_THEME,
  previewScale,
  previewSize,
  previewTheme,
  previewUrl,
  readyMessage,
  receivedTheme,
  sampleScenes,
  SAMPLE_PAGE_URL,
  themeMessage,
} from './preview';
import { viewEntries } from './views/directory';
import { parseRoute, viewPath } from './views/route';

const ORIGIN = 'http://race.local:8080';
const file = (path: string) => `/api/extensions/club/files/${path}?v=0123456789abcdef`;
const blob = `blob:${ORIGIN}/6f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f`;

function theme(changes: Partial<Theme> = {}): Theme {
  return {
    id: 'club',
    name: 'Club',
    version: '1.0.0',
    builtin: false,
    light: { accent: '#2563eb' },
    dark: { accent: '#38bdf8' },
    fonts: {
      text: {
        family: 'Club Sans',
        files: [{ url: file('fonts/club.woff2'), weight: '400', style: null }],
      },
      numbers: { family: 'JetBrains Mono', files: [] },
    },
    logo: { light: file('logo.svg'), dark: null },
    background: { light: null, dark: file('night.webp'), fit: 'cover' },
    ...changes,
  };
}

const sample: PreviewSample = {
  result: 0,
  length_ms: 60_000,
  scenes: [
    { scene: 'start_lights', at_ms: 1_500 },
    { scene: 'racing', at_ms: 20_000 },
    { scene: 'paused', at_ms: 30_500 },
    { scene: 'finished', at_ms: 58_000 },
  ],
};

describe('the addresses of a preview', () => {
  it('shows each scene of the sample race as a paused replay of result 0', () => {
    const urls = sampleScenes(sample).map((scene) =>
      previewUrl({ area: 'display', view: 'slotpilot-tv', scene }, 'dark'),
    );
    expect(urls).toEqual([
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=1500&replay_paused=on&mode=dark',
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=20000&replay_paused=on&mode=dark',
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=30500&replay_paused=on&mode=dark',
      '/view/slotpilot-tv?preview=1&replay=0&replay_at=58000&replay_paused=on&mode=dark',
    ]);
  });

  it('keeps the scenes in the order of the replay and leaves out ones it does not know', () => {
    const odd = {
      ...sample,
      scenes: [
        { scene: 'finished', at_ms: 58_000 },
        { scene: 'crash', at_ms: 10_000 },
        { scene: 'racing', at_ms: 20_000 },
      ],
    } as unknown as PreviewSample;
    expect(sampleScenes(odd).map((scene) => scene.scene)).toEqual(['racing', 'finished']);
  });

  it('shows the race as it is, live', () => {
    expect(previewUrl({ area: 'display', view: 'slotpilot-phone', scene: null }, 'light')).toBe(
      '/view/slotpilot-phone?preview=1&mode=light',
    );
    expect(previewUrl({ area: 'display', view: 'slotpilot-tower', scene: null }, null)).toBe(
      '/view/slotpilot-tower?preview=1',
    );
  });

  it('opens each view at its path, and the page reads it back as that view', () => {
    const scene = sample.scenes[1];
    for (const entry of viewEntries()) {
      const url = previewUrl({ area: 'display', view: entry.id, scene }, null);
      expect(url).toBe(`${viewPath(entry.id)}?preview=1&replay=0&replay_at=20000&replay_paused=on`);
      const read = new URL(url, ORIGIN);
      expect(parseRoute(read.pathname, read.search)).toMatchObject({
        page: 'view',
        preview: true,
        settings: { design: entry.id },
      });
    }
  });

  it('shows the interface on the sample page', () => {
    expect(previewUrl({ area: 'interface' }, 'dark')).toBe(`${SAMPLE_PAGE_URL}?mode=dark`);
    expect(previewUrl({ area: 'interface' }, null)).toBe(SAMPLE_PAGE_URL);
  });

  it('opens pages that read back as a preview in the right area and scheme', () => {
    const scene = sample.scenes[1];
    const url = new URL(
      previewUrl({ area: 'display', view: 'slotpilot-tv', scene }, 'dark'),
      ORIGIN,
    );
    const route = parseRoute(url.pathname, url.search);
    expect(route).toMatchObject({ page: 'view', preview: true, replay: 0 });
    expect(route.page === 'view' && route.settings.mode).toBe('dark');
    const page = new URL(previewUrl({ area: 'interface' }, 'light'), ORIGIN);
    expect(parseRoute(page.pathname, page.search)).toEqual({
      page: 'design-sample',
      mode: 'light',
    });
  });
});

describe('the size of a preview', () => {
  it('loads each page at the size it is made for', () => {
    expect(previewSize({ area: 'display', view: 'slotpilot-tv', scene: null })).toEqual({
      width: 1920,
      height: 1080,
    });
    expect(previewSize({ area: 'display', view: 'slotpilot-tower', scene: null })).toEqual({
      width: 1080,
      height: 1920,
    });
    expect(previewSize({ area: 'display', view: 'slotpilot-phone', scene: null })).toEqual({
      width: 390,
      height: 844,
    });
    expect(previewSize({ area: 'interface' })).toEqual({ width: 1280, height: 800 });
  });

  it('scales it down to fit the box, keeping its shape, never up', () => {
    const tv = { width: 1920, height: 1080 };
    expect(previewScale(tv, { width: 960, height: 1000 })).toBe(0.5);
    expect(previewScale(tv, { width: 960, height: 270 })).toBe(0.25);
    expect(previewScale({ width: 390, height: 844 }, { width: 2000, height: 2000 })).toBe(1);
    expect(previewScale(tv, { width: 0, height: 400 })).toBe(0);
  });
});

describe('the messages', () => {
  it('builds a theme message as plain data that can be posted', () => {
    const shown = theme();
    const message = themeMessage('display', shown);
    expect(message).toEqual({ type: PREVIEW_THEME, area: 'display', theme: shown });
    expect(message.theme).not.toBe(shown);
    expect(structuredClone(message)).toEqual(message);
    expect(themeMessage('interface', null)).toEqual({
      type: PREVIEW_THEME,
      area: 'interface',
      theme: null,
    });
    expect(readyMessage('display')).toEqual({ type: PREVIEW_READY, area: 'display' });
  });

  it('takes a theme the service gives, and a draft with files not saved yet', () => {
    expect(previewTheme(theme(), ORIGIN)).toEqual(theme());
    const draft = theme({
      id: 'new',
      version: null,
      logo: { light: blob, dark: null },
      fonts: {
        headings: { family: 'Draft', files: [{ url: blob, weight: null, style: 'italic' }] },
      },
    });
    expect(previewTheme(draft, ORIGIN)).toEqual(draft);
  });

  it('refuses a theme that breaks a rule of the service', () => {
    const refused: unknown[] = [
      null,
      'club',
      { ...theme(), light: { accent: 'red' } },
      { ...theme(), dark: { 'not-a-value': '#000000' } },
      { ...theme(), light: { accent: '#000; } body { display: none' } },
      { ...theme(), fonts: { text: { family: 'Evil"; }', files: [] } } },
      { ...theme(), fonts: { text: { family: 'Not Bundled', files: [] } } },
      { ...theme(), fonts: { emoji: { family: 'serif', files: [] } } },
      {
        ...theme(),
        fonts: { text: { family: 'Club', files: [{ url: 'https://evil.example/f.woff2' }] } },
      },
      {
        ...theme(),
        fonts: {
          text: { family: 'Club', files: [{ url: file('a.woff2'), weight: 'heavy', style: null }] },
        },
      },
      { ...theme(), logo: { light: 'javascript:alert(1)', dark: null } },
      { ...theme(), logo: { light: 'blob:http://evil.example/6f1c2d3e', dark: null } },
      { ...theme(), background: { light: null, dark: null, fit: 'stretch' } },
      { ...theme(), id: 7 },
      { ...theme(), name: null },
      { ...theme(), builtin: 'no' },
    ];
    for (const value of refused) expect(previewTheme(value, ORIGIN)).toBeNull();
  });
});

describe('who a message is taken from', () => {
  const parent = { name: 'the page around the frame' };
  const page = { origin: ORIGIN, parent, area: 'display' as const };
  const event = (data: unknown, changes: Partial<{ origin: string; source: unknown }> = {}) => ({
    origin: ORIGIN,
    source: parent,
    data,
    ...changes,
  });

  it('takes a theme from the page around the frame, of its own origin and for its area', () => {
    expect(receivedTheme(event(themeMessage('display', theme())), page)).toEqual({
      theme: theme(),
    });
    expect(receivedTheme(event(themeMessage('display', null)), page)).toEqual({ theme: null });
  });

  it('ignores another origin, another window, another area and other messages', () => {
    const message = themeMessage('display', theme());
    expect(receivedTheme(event(message, { origin: 'http://evil.example' }), page)).toBeUndefined();
    expect(receivedTheme(event(message, { source: { other: true } }), page)).toBeUndefined();
    expect(receivedTheme(event(message, { source: null }), page)).toBeUndefined();
    expect(receivedTheme(event(themeMessage('interface', theme())), page)).toBeUndefined();
    expect(receivedTheme(event({ type: 'something.else', area: 'display' }), page)).toBeUndefined();
    expect(receivedTheme(event('slotpilot.preview.theme'), page)).toBeUndefined();
  });

  it('ignores an invalid theme', () => {
    const bad = { type: PREVIEW_THEME, area: 'display', theme: { ...theme(), light: 'x' } };
    expect(receivedTheme(event(bad), page)).toBeUndefined();
  });

  it('takes the frame ready only from its own frame and origin', () => {
    const frame = { name: 'the frame' };
    const ready = { origin: ORIGIN, source: frame, data: readyMessage('interface') };
    expect(isReady(ready, ORIGIN, frame, 'interface')).toBe(true);
    expect(isReady(ready, ORIGIN, frame, 'display')).toBe(false);
    expect(isReady({ ...ready, origin: 'http://evil.example' }, ORIGIN, frame, 'interface')).toBe(
      false,
    );
    expect(isReady({ ...ready, source: parent }, ORIGIN, frame, 'interface')).toBe(false);
    expect(isReady(ready, ORIGIN, null, 'interface')).toBe(false);
  });
});

describe('listening in the frame', () => {
  afterEach(() => vi.unstubAllGlobals());

  function framed(top = false) {
    const listeners: ((event: unknown) => void)[] = [];
    const parent = { postMessage: vi.fn() };
    const window = {
      location: { origin: ORIGIN },
      parent: null as unknown,
      addEventListener: vi.fn((_: string, listener: (event: unknown) => void) =>
        listeners.push(listener),
      ),
      removeEventListener: vi.fn(),
    };
    window.parent = top ? window : parent;
    vi.stubGlobal('window', window);
    const send = (data: unknown, origin = ORIGIN, source: unknown = parent) =>
      listeners.forEach((listener) => listener({ data, origin, source }));
    return { window, parent, send };
  }

  it('says it is ready, then shows each valid theme for its area', () => {
    const { window, parent, send } = framed();
    const show = vi.fn();
    const stop = listenForThemes('interface', show);
    expect(parent.postMessage).toHaveBeenCalledWith(readyMessage('interface'), ORIGIN);
    send(themeMessage('interface', theme()));
    send(themeMessage('interface', theme()), 'http://evil.example');
    send(themeMessage('display', theme()));
    send({ type: PREVIEW_THEME, area: 'interface', theme: { light: [] } });
    send(themeMessage('interface', null));
    expect(show.mock.calls).toEqual([[theme()], [null]]);
    stop();
    expect(window.removeEventListener).toHaveBeenCalled();
  });

  it('does nothing on a page that is not in a frame', () => {
    const { window } = framed(true);
    listenForThemes('display', vi.fn())();
    expect(window.addEventListener).not.toHaveBeenCalled();
  });
});
