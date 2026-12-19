/// <reference types="node" />
// The example plugins of examples/plugins/ (outside the UI) loaded as
// SlotPilot loads a plugin's module, mounted with the published interface
// of a sample view or block in a small stand-in for the DOM (the tests run
// without a browser), and unmounted again: what they show, that they
// follow changes, and that nothing of theirs stays.

import { fileURLToPath, pathToFileURL } from 'node:url';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Announcement, Snapshot, Standing } from '../protocol';
import type { BlockApi } from '../views/blockApi';
import { PluginModules, publishedBlock, publishedView } from '../views/pluginModules';
import {
  VIEW_API,
  type ViewAnnouncement,
  type ViewApi,
  type ViewHandle,
  type ViewModule,
} from '../views/viewApi';

const EXAMPLES = new URL('../../../../examples/plugins/', import.meta.url);

/** An element of the stand-in DOM, with what the examples use of one. */
class FakeElement {
  readonly tagName: string;
  readonly ownerDocument: FakeDocument;
  className = '';
  children: FakeElement[] = [];
  parent: FakeElement | null = null;
  readonly attributes = new Map<string, string>();
  readonly styles = new Map<string, string>();
  #text = '';

  constructor(tag: string, document: FakeDocument) {
    this.tagName = tag.toUpperCase();
    this.ownerDocument = document;
  }

  get textContent(): string {
    return this.#text + this.children.map((child) => child.textContent).join('');
  }
  set textContent(text: string) {
    this.#text = text;
    this.#detach();
  }

  readonly style = {
    setProperty: (name: string, value: string) => void this.styles.set(name, value),
  };

  readonly classList = {
    toggle: (name: string, on: boolean) => {
      const names = new Set(this.className.split(' ').filter(Boolean));
      if (on) names.add(name);
      else names.delete(name);
      this.className = [...names].join(' ');
    },
    contains: (name: string) => this.className.split(' ').includes(name),
  };

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  append(...nodes: FakeElement[]): void {
    for (const node of nodes) {
      node.remove();
      node.parent = this;
      this.children.push(node);
    }
  }

  replaceChildren(...nodes: FakeElement[]): void {
    this.#text = '';
    this.#detach();
    this.append(...nodes);
  }

  remove(): void {
    if (this.parent === null) return;
    this.parent.children = this.parent.children.filter((child) => child !== this);
    this.parent = null;
  }

  #detach(): void {
    for (const child of this.children) child.parent = null;
    this.children = [];
  }

  /** Every element below this one with the class `name`. */
  find(name: string): FakeElement[] {
    return this.children.flatMap((child) => [
      ...(child.className.split(' ').includes(name) ? [child] : []),
      ...child.find(name),
    ]);
  }
}

class FakeDocument {
  createElement(tag: string): FakeElement {
    return new FakeElement(tag, this);
  }
}

function standing(lane: number, laps: number, last: number, best: number): Standing {
  return {
    lane,
    laps,
    last_lap_ms: last,
    best_lap_ms: best,
  } as Standing;
}

/** A sample view: the interface as the frame gives it, over state the
 * test changes, which tells its listeners as the frame does. */
function sampleView(options: Record<string, number | boolean> = {}) {
  const listeners = new Set<() => void>();
  const heard = new Set<(announcement: ViewAnnouncement) => void>();
  const state = {
    snapshot: {
      elapsed_ms: 61_500,
      standings: [standing(2, 12, 4_321, 4_100), standing(0, 11, 4_500, 4_200)],
    } as unknown as Snapshot,
    shown: [0, 1, 2, 3] as number[],
    revision: 'dark',
    colours: { leader: '#fbbf24', accent: '#38bdf8' } as Record<string, string>,
    width: 1600,
  };
  const view: ViewApi & Pick<BlockApi, 'unit' | 'pluginData'> = {
    api: VIEW_API,
    id: 'board-view',
    get snapshot() {
      return state.snapshot;
    },
    status: null,
    source: 'live',
    replay: null,
    preview: false,
    connected: true,
    get area() {
      return { width: state.width, height: 100 };
    },
    lanes: {
      get shown() {
        return state.shown;
      },
      canChoose: false,
      choose() {},
    },
    log: [],
    onAnnouncement(listener) {
      heard.add(listener);
      return () => heard.delete(listener);
    },
    look: {
      scheme: 'dark',
      language: 'en',
      get revision() {
        return state.revision;
      },
      value: (name) => state.colours[name] ?? null,
      logo: null,
      trackLogo: null,
      shownLogo: '/logo-dark.svg',
    },
    speed: 'scale',
    ghost: null,
    options,
    plugin: { id: 'board-view', version: '1.0.0', settings: { club: 'Slot club' } },
    format: {
      lapTime: (ms) => (ms === null ? '–' : (ms / 1000).toFixed(3)),
      raceClock: (ms) => `clock ${ms}`,
      laneName: (lane) => `Driver ${lane + 1}`,
    },
    has: () => false,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    unit: 0.5,
    pluginData: null,
  };
  const change = (apply: (now: typeof state) => void) => {
    apply(state);
    for (const listener of listeners) listener();
  };
  const announce = (text: string | null) => {
    const event = { type: 'lap_completed', lane: 0 } as unknown as Announcement;
    for (const listener of heard) listener({ event, text, at_ms: 0 });
  };
  return { view, change, announce, listeners, heard };
}

/** The module at `path` of the example `name`, loaded as SlotPilot loads
 * a plugin's module. */
function load(name: string, path: string): Promise<ViewModule> {
  const file = fileURLToPath(new URL(`${name}/`, EXAMPLES));
  const modules = new PluginModules(
    (url) => import(/* @vite-ignore */ url),
    async () => {},
  );
  return modules.load(pathToFileURL(file).href + '/', path);
}

function mount(module: ViewModule, view: ViewApi) {
  const target = new FakeDocument().createElement('div');
  const handle: ViewHandle = module.mount(target as unknown as HTMLElement, view);
  return { target, root: target.children[0], handle };
}

describe('the example board-view', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  describe('its view, the lap board', () => {
    it('shows the club, the race clock and a row per lane shown in the order of the race', async () => {
      const { view } = sampleView({ rows: 8, best: true });
      const { root } = mount(await load('board-view', 'web/board.js'), publishedView(view));
      expect(root.className).toBe('board-view');
      expect(root.children[0].tagName).toBe('LINK');
      expect(root.children[0].attributes.get('href')).toMatch(/\/board-view\/web\/board\.css$/);
      expect(root.find('board-view-club')[0].textContent).toBe('Slot club');
      expect(root.find('board-view-clock')[0].textContent).toBe('clock 61500');
      const rows = root.find('board-view-row');
      expect(rows.map((row) => row.textContent)).toEqual([
        '1Driver 3124.3214.100',
        '2Driver 1114.5004.200',
      ]);
      expect(rows[0].className).toBe('board-view-row leader');
      expect(root.styles.get('--board-view-leader')).toBe('#fbbf24');
      expect(root.styles.get('--board-view-accent')).toBe('#38bdf8');
    });

    it('takes the highlight for the leader when the theme sets no colour for it', async () => {
      const { view, change } = sampleView();
      change((state) => (state.colours = { highlight: '#b45309', accent: '#2563eb' }));
      const { root } = mount(await load('board-view', 'web/board.js'), publishedView(view));
      expect(root.styles.get('--board-view-leader')).toBe('#b45309');
      expect(root.styles.get('--board-view-accent')).toBe('#2563eb');
    });

    it('keeps to its settings and the lanes shown', async () => {
      const { view } = sampleView({ rows: 1, best: false });
      const { root } = mount(await load('board-view', 'web/board.js'), publishedView(view));
      expect(root.find('board-view-row').map((row) => row.textContent)).toEqual([
        '1Driver 3124.321',
      ]);
    });

    it('follows the race, the lanes and the look', async () => {
      const { view, change } = sampleView();
      const { root } = mount(await load('board-view', 'web/board.js'), publishedView(view));
      change((state) => {
        state.snapshot = { ...state.snapshot, elapsed_ms: 62_000 };
        state.shown = [0];
        state.colours = { leader: 'red', accent: 'blue' };
      });
      expect(root.find('board-view-clock')[0].textContent).toBe('clock 62000');
      expect(root.find('board-view-row').map((row) => row.textContent)).toEqual([
        '1Driver 1114.5004.200',
      ]);
      // The look's values are read again only with a new revision.
      expect(root.styles.get('--board-view-leader')).toBe('#fbbf24');
      change((state) => (state.revision = 'light'));
      expect(root.styles.get('--board-view-leader')).toBe('red');
    });

    it('shows the latest race event with a text for ten seconds', async () => {
      const { view, announce } = sampleView();
      const { root } = mount(await load('board-view', 'web/board.js'), publishedView(view));
      const news = root.find('board-view-news')[0];
      announce('Driver 1: 4.500');
      announce(null);
      expect(news.textContent).toBe('Driver 1: 4.500');
      vi.advanceTimersByTime(9_999);
      expect(news.textContent).toBe('Driver 1: 4.500');
      vi.advanceTimersByTime(1);
      expect(news.textContent).toBe('');
    });

    it('takes away all it added and ends all it started when unmounted', async () => {
      const { view, announce, listeners, heard } = sampleView();
      const { target, handle } = mount(
        await load('board-view', 'web/board.js'),
        publishedView(view),
      );
      announce('Fastest lap');
      expect(vi.getTimerCount()).toBe(1);
      handle.unmount();
      expect(target.children).toEqual([]);
      expect(listeners.size).toBe(0);
      expect(heard.size).toBe(0);
      expect(vi.getTimerCount()).toBe(0);
    });
  });

  describe('its block, the latest event', () => {
    it('is a default export with mount, and shows the club and the race clock', async () => {
      const { view } = sampleView({ clock: true });
      const { root } = mount(await load('board-view', 'web/news.js'), publishedBlock(view));
      expect(root.className).toBe('board-view-block');
      expect(root.children[0].tagName).toBe('LINK');
      expect(root.find('board-view-block-text')[0].textContent).toBe('Slot club');
      expect(root.find('board-view-block-clock')[0].textContent).toBe('clock 61500');
    });

    it('shows the latest race event for ten seconds, and no clock when its setting says so', async () => {
      const { view, announce } = sampleView({ clock: false });
      const { root } = mount(await load('board-view', 'web/news.js'), publishedBlock(view));
      expect(root.find('board-view-block-clock')[0].textContent).toBe('');
      announce('Driver 3 leads');
      expect(root.find('board-view-block-text')[0].textContent).toBe('Driver 3 leads');
      expect(root.classList.contains('event')).toBe(true);
      vi.advanceTimersByTime(10_000);
      expect(root.find('board-view-block-text')[0].textContent).toBe('Slot club');
      expect(root.classList.contains('event')).toBe(false);
    });

    it('drops the clock in a narrow field', async () => {
      const { view, change } = sampleView();
      const { root } = mount(await load('board-view', 'web/news.js'), publishedBlock(view));
      expect(root.classList.contains('narrow')).toBe(false);
      change((state) => (state.width = 150));
      expect(root.classList.contains('narrow')).toBe(true);
    });

    it('takes away all it added and ends all it started when unmounted', async () => {
      const { view, announce, listeners, heard } = sampleView();
      const { target, handle } = mount(
        await load('board-view', 'web/news.js'),
        publishedBlock(view),
      );
      announce('Race over');
      handle.unmount();
      expect(target.children).toEqual([]);
      expect(listeners.size).toBe(0);
      expect(heard.size).toBe(0);
      expect(vi.getTimerCount()).toBe(0);
    });
  });
});
