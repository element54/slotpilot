import { afterEach, describe, expect, it, vi } from 'vitest';
import type { LayoutDetail, PreviewSample, Theme } from './api';
import { starterLayout } from './blockLayouts/format';
import type { PreviewMeasure } from './layoutEditor';
import {
  blocksMessage,
  isReady,
  layoutMessage,
  listenForLayouts,
  listenForThemes,
  PREVIEW_BLOCKS,
  PREVIEW_LAYOUT,
  previewLayout,
  previewMeasure,
  receivedLayout,
  receivedMeasure,
  sendBlocks,
  trackSpans,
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
import { LAYOUT_DRAFT_VIEW } from './views/viewIds';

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

  it('loads the draft of the layout editor at the size of the variant edited', () => {
    const draft = (shape?: 'wide' | 'tall' | 'phone') =>
      previewSize({ area: 'display', view: LAYOUT_DRAFT_VIEW, scene: null, shape });
    expect(draft()).toEqual({ width: 1920, height: 1080 });
    expect(draft('wide')).toEqual({ width: 1920, height: 1080 });
    expect(draft('tall')).toEqual({ width: 1080, height: 1920 });
    expect(draft('phone')).toEqual({ width: 390, height: 844 });
  });

  it('opens the draft as a preview of its own view', () => {
    const url = previewUrl({ area: 'display', view: LAYOUT_DRAFT_VIEW, scene: null }, 'light');
    expect(url).toBe(`/view/${LAYOUT_DRAFT_VIEW}?preview=1&mode=light`);
    const page = new URL(url, ORIGIN);
    expect(parseRoute(page.pathname, page.search)).toMatchObject({
      page: 'view',
      preview: true,
      settings: { design: LAYOUT_DRAFT_VIEW },
    });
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

describe('the draft of the layout editor in the frame', () => {
  afterEach(() => vi.unstubAllGlobals());

  function detail(changes: Partial<LayoutDetail> = {}): LayoutDetail {
    return {
      id: 'draft',
      name: 'Club layout',
      version: '',
      enabled: true,
      own: true,
      layout: starterLayout() as unknown as LayoutDetail['layout'],
      files: { 'images/logo.png': file('images/logo.png'), 'images/new.png': blob },
      other_files: [],
      ...changes,
    };
  }

  const measure: PreviewMeasure = {
    variant: 'wide',
    columns: [
      [40, 120],
      [144, 224],
    ],
    rows: [[32, 100]],
    blocks: [{ x: 40, y: 32, width: 184, height: 68 }, null],
  };

  it('sends the draft as plain data, and the frame takes it by the rules of the service', () => {
    const shown = detail();
    const message = layoutMessage(shown);
    expect(message).toEqual({ type: PREVIEW_LAYOUT, layout: shown });
    expect(message.layout).not.toBe(shown);
    expect(previewLayout(structuredClone(message.layout), ORIGIN)).toEqual(shown);
  });

  it('refuses a draft that breaks a rule or loads a file from elsewhere', () => {
    const starter = starterLayout();
    const broken = {
      variants: { ...starter.variants, wide: { ...starter.variants.wide, columns: 30 } },
    };
    expect(
      previewLayout(detail({ layout: broken as unknown as LayoutDetail['layout'] }), ORIGIN),
    ).toBeNull();
    expect(
      previewLayout(detail({ files: { 'images/a.png': 'https://evil.example/a.png' } }), ORIGIN),
    ).toBeNull();
    expect(
      previewLayout(detail({ files: { 'images/a.png': 'blob:http://evil.example/1-2' } }), ORIGIN),
    ).toBeNull();
    expect(previewLayout({ ...detail(), name: 3 }, ORIGIN)).toBeNull();
    expect(previewLayout(null, ORIGIN)).toBeNull();
  });

  it('takes a draft only from the page around the frame, of its own origin', () => {
    const parent = {};
    const page = { origin: ORIGIN, parent };
    const event = (data: unknown, origin = ORIGIN, source: unknown = parent) => ({
      data,
      origin,
      source,
    });
    expect(receivedLayout(event(layoutMessage(detail())), page)).toEqual(detail());
    expect(receivedLayout(event(layoutMessage(detail()), 'http://evil.example'), page)).toBe(
      undefined,
    );
    expect(receivedLayout(event(layoutMessage(detail()), ORIGIN, {}), page)).toBe(undefined);
    expect(receivedLayout(event(themeMessage('display', null)), page)).toBe(undefined);
    expect(
      receivedLayout(event({ type: PREVIEW_LAYOUT, layout: { ...detail(), files: 1 } }), page),
    ).toBe(undefined);
  });

  it('listens in a frame, says it is ready and shows each draft taken', () => {
    const listeners: ((event: unknown) => void)[] = [];
    const parent = { postMessage: vi.fn() };
    vi.stubGlobal('window', {
      location: { origin: ORIGIN },
      parent,
      addEventListener: (_: string, listener: (event: unknown) => void) => listeners.push(listener),
      removeEventListener: vi.fn(),
    });
    const show = vi.fn();
    listenForLayouts(show);
    expect(parent.postMessage).toHaveBeenCalledWith(readyMessage('display'), ORIGIN);
    for (const listener of listeners) {
      listener({ data: layoutMessage(detail()), origin: ORIGIN, source: parent });
      listener({ data: layoutMessage(detail()), origin: 'http://evil.example', source: parent });
    }
    expect(show.mock.calls).toEqual([[detail()]]);
    sendBlocks(measure);
    expect(parent.postMessage).toHaveBeenLastCalledWith(blocksMessage(measure), ORIGIN);
  });

  it('reports what it measured, and the page around it takes it only from its frame', () => {
    const frame = {};
    const message = blocksMessage(measure);
    expect(message).toEqual({ type: PREVIEW_BLOCKS, measure });
    const event = (data: unknown, origin = ORIGIN, source: unknown = frame) => ({
      data,
      origin,
      source,
    });
    expect(receivedMeasure(event(message), ORIGIN, frame)).toEqual(measure);
    expect(receivedMeasure(event(message, 'http://evil.example'), ORIGIN, frame)).toBe(undefined);
    expect(receivedMeasure(event(message, ORIGIN, {}), ORIGIN, frame)).toBe(undefined);
    expect(receivedMeasure(event(readyMessage('display')), ORIGIN, frame)).toBe(undefined);
  });

  it('refuses a measure of another shape', () => {
    expect(previewMeasure(measure)).toEqual(measure);
    expect(previewMeasure({ ...measure, variant: 'square' })).toBeNull();
    expect(previewMeasure({ ...measure, columns: [] })).toBeNull();
    expect(previewMeasure({ ...measure, rows: [[10, 5]] })).toBeNull();
    expect(previewMeasure({ ...measure, blocks: [{ x: 1, y: 2, width: -1, height: 3 }] })).toBe(
      null,
    );
    expect(
      previewMeasure({ ...measure, blocks: [{ x: Infinity, y: 0, width: 1, height: 1 }] }),
    ).toBe(null);
  });

  it('reads the tracks of a grid as the browser resolves them', () => {
    expect(trackSpans('100px 50.5px 0px', 40, 24)).toEqual([
      [40, 140],
      [164, 214.5],
      [238.5, 238.5],
    ]);
    expect(trackSpans(' 10px ', 0, 0)).toEqual([[0, 10]]);
    expect(trackSpans('1fr 10px', 0, 0)).toBeNull();
    expect(trackSpans('none', 0, 0)).toBeNull();
  });
});
