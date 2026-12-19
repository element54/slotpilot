import { describe, expect, it, vi } from 'vitest';
import { extensionApi } from '../designValues';
import type { FormDescription } from '../form/described';
import { translate, type MessageKey } from '../i18n';
import type { Role } from '../api';
import type { Snapshot, Status } from '../protocol';
import { BlockContext, type BlockSources } from './blockContext.svelte';
import type { ViewAnnouncement, ViewLogEntry } from './viewApi';
import { ViewContext, type ViewSources, type Watch } from './viewContext.svelte';

/** A snapshot told apart by its clock; it is handed on as it is. */
const snapshot = (elapsed_ms: number) => ({ elapsed_ms }) as Snapshot;

/** What the frame would give, changeable by the test. */
function frame() {
  return {
    snapshot: snapshot(0),
    status: null as Status | null,
    area: { width: 1600, height: 900 },
    lanes: [0, 1] as readonly number[],
    log: [] as ViewLogEntry[],
    language: 'en' as 'de' | 'en',
    settings: [{ type: 'text', key: 'title', label: 'Title', default: 'View' }] as FormDescription,
    options: { title: 'Evening' } as Record<string, string>,
    role: null as Role | null,
  };
}

/** The frame's sources over `shown`, with the names of those read. */
function viewSources(shown: ReturnType<typeof frame>, reads: string[]): ViewSources {
  const read =
    <K extends keyof ReturnType<typeof frame>>(key: K) =>
    () => {
      reads.push(key);
      return shown[key];
    };
  return {
    id: () => 'slotpilot-tv',
    snapshot: read('snapshot'),
    status: read('status'),
    source: () => 'live',
    preview: () => false,
    connected: () => true,
    area: read('area'),
    lanes: read('lanes'),
    canChoose: () => false,
    chooseLanes: () => {},
    log: read('log'),
    scheme: () => 'dark',
    language: read('language'),
    revision: () => 'dark  3 0',
    logo: () => null,
    trackLogo: () => null,
    showLogo: () => true,
    speed: () => 'scale',
    ghost: () => null,
    settings: read('settings'),
    options: read('options'),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
    commands: {
      role: () => shown.role,
      raceControl: () => null,
      error: () => null,
      lost: () => false,
      send: () => {},
    },
  };
}

/** What a layout gives one block, changeable by the test. */
function field() {
  return {
    area: { width: 400, height: 225 },
    unit: 0.5,
    settings: [
      { type: 'number', key: 'laps', label: 'Laps', default: 5, min: 1, max: 20 },
      { type: 'switch', key: 'weather', label: 'Weather', default: true },
    ] as FormDescription,
    options: { laps: 9, weather: false, other: 'x' } as Record<string, unknown>,
    pluginData: null as unknown,
    image: null as string | null,
  };
}

function blockSources(given: ReturnType<typeof field>, reads: string[]): BlockSources {
  const read =
    <K extends keyof ReturnType<typeof field>>(key: K) =>
    () => {
      reads.push(`block.${key}`);
      return given[key];
    };
  return {
    area: read('area'),
    unit: read('unit'),
    settings: read('settings'),
    options: read('options'),
    pluginData: read('pluginData'),
    image: read('image'),
  };
}

/** A watch that runs nothing by itself: the test calls `changed`. */
function fakeWatch() {
  const watches: { changed: () => void; stopped: boolean }[] = [];
  const watch: Watch = (read, changed) => {
    const one = { changed, stopped: false };
    watches.push(one);
    read();
    return () => (one.stopped = true);
  };
  return { watch, watches };
}

/** A view context and one block's in it. */
function setup() {
  const shown = frame();
  const given = field();
  const reads: string[] = [];
  const { watch, watches } = fakeWatch();
  const view = new ViewContext(viewSources(shown, reads), watch);
  const block = new BlockContext(view, blockSources(given, reads), watch);
  return { shown, given, reads, view, block, watches };
}

describe('BlockContext', () => {
  it('has the field of its block: its area and the unit of its design pixels', () => {
    const { given, block, view } = setup();
    expect(block.area).toBe(given.area);
    expect(view.area).toEqual({ width: 1600, height: 900 });
    expect(block.unit).toBe(0.5);
    given.area = { width: 200, height: 100 };
    given.unit = 0.25;
    expect(block.area).toEqual({ width: 200, height: 100 });
    expect(block.unit).toBe(0.25);
  });

  it("gives its block's own settings by the block's description, not the view's", () => {
    const { given, block, view } = setup();
    expect(view.options).toEqual({ title: 'Evening' });
    expect(block.options).toEqual({ laps: 9, weather: false });
    given.options = { laps: 99, weather: 'no' };
    expect(block.options).toEqual({ laps: 5, weather: true });
  });

  it('keeps two blocks of one view apart', () => {
    const { view } = setup();
    const reads: string[] = [];
    const first = new BlockContext(view, blockSources(field(), reads));
    const other = field();
    other.options = { laps: 3 };
    const second = new BlockContext(view, blockSources(other, reads));
    expect(first.options.laps).toBe(9);
    expect(second.options.laps).toBe(3);
  });

  it("has no data of a plugin's service unless given", () => {
    const { given, block, view } = setup();
    expect(block.pluginData).toBeNull();
    given.pluginData = { wind: 3 };
    expect(block.pluginData).toBe(given.pluginData);
    const bare = new BlockContext(view, { ...blockSources(field(), []), pluginData: undefined });
    expect(bare.pluginData).toBeNull();
  });

  it('names the plugin it is of, none unless given, whatever the view is of', () => {
    const { view } = setup();
    const plugin = { id: 'club', version: '2.0.0', settings: {} };
    const block = new BlockContext(view, { ...blockSources(field(), []), plugin: () => plugin });
    expect(block.plugin).toBe(plugin);
    expect(new BlockContext(view, blockSources(field(), [])).plugin).toBeNull();
  });

  it("has the image its layout gives it, served from the layout's package, none unless given", () => {
    const { given, block, view } = setup();
    expect(block.image).toBeNull();
    given.image = '/api/extensions/club/files/images/club.svg?v=1';
    expect(block.image).toBe(given.image);
    const bare = new BlockContext(view, { ...blockSources(field(), []), image: undefined });
    expect(bare.image).toBeNull();
  });

  it('hands on all else of the view as it is, without a copy', () => {
    const { shown, block, view } = setup();
    expect(block.api).toBe(extensionApi);
    expect(block.id).toBe('slotpilot-tv');
    expect(block.snapshot).toBe(shown.snapshot);
    shown.snapshot = snapshot(1_000);
    shown.log = [{ id: 0, at_ms: 1_000, text: 'Fastest lap' }];
    shown.status = { revision: 2 } as unknown as Status;
    expect(block.snapshot).toBe(shown.snapshot);
    expect(block.log).toBe(shown.log);
    expect(block.status).toBe(shown.status);
    expect(block.lanes).toBe(view.lanes);
    expect(block.look).toBe(view.look);
    expect(block.format).toBe(view.format);
    expect(block.replay).toBe(view.replay);
    expect(block.has('publish')).toBe(view.has('publish'));
    expect(block).toMatchObject({
      source: 'live',
      preview: false,
      connected: true,
      speed: 'scale',
      ghost: null,
    });
    shown.language = 'de';
    expect(block.t('view.design.tv')).toBe(translate('de', 'view.design.tv'));
  });

  it('gives its block only the commands its entry gives, none unless given', () => {
    const { shown, view } = setup();
    shown.snapshot = { ...snapshot(0), state: 'running', start_lights: null } as Snapshot;
    shown.role = 'admin';
    expect(view.commands.buttons).toEqual({ chaos: true, toggle: 'pause' });
    const bare = new BlockContext(view, blockSources(field(), []));
    expect(bare.commands.buttons).toEqual({ chaos: false, toggle: null });
    let gives: 'none' | 'chaos' | 'race_control' = 'chaos';
    const chaos = new BlockContext(view, {
      ...blockSources(field(), []),
      commands: () => gives,
      controls: () => 'chaos',
    });
    expect(chaos.commands.buttons).toEqual({ chaos: true, toggle: null });
    gives = 'race_control';
    expect(chaos.commands.buttons).toEqual({ chaos: true, toggle: 'pause' });
  });

  it('says what the display is logged in as', () => {
    const { shown, block, view } = setup();
    expect(block.login).toBeNull();
    shown.role = 'admin';
    expect(view.login).toBe('admin');
    expect(block.login).toBe('admin');
  });

  it("hands on the view's race events", () => {
    const { block, view } = setup();
    const heard: ViewAnnouncement[] = [];
    const stop = block.onAnnouncement((each) => heard.push(each));
    const paused: ViewAnnouncement = { event: { kind: 'race_paused' }, text: null, at_ms: 1 };
    view.announce([paused]);
    expect(heard).toEqual([paused]);
    stop();
    view.announce([paused]);
    expect(heard).toHaveLength(1);
  });

  describe('subscribe', () => {
    it('watches nothing without a listener', () => {
      const { watches } = setup();
      expect(watches).toHaveLength(0);
    });

    it("watches the view's sources and its own once, for all its listeners", () => {
      const { block, reads, watches } = setup();
      block.subscribe(() => {});
      block.subscribe(() => {});
      expect(watches).toHaveLength(1);
      for (const key of Object.keys(frame()).filter((key) => key !== 'role')) {
        expect(reads, key).toContain(key);
      }
      for (const key of Object.keys(field())) expect(reads, key).toContain(`block.${key}`);
    });

    it('calls every listener on a change, until the last one leaves', () => {
      const { block, watches } = setup();
      const first = vi.fn();
      const second = vi.fn();
      const stopFirst = block.subscribe(first);
      const stopSecond = block.subscribe(second);
      watches[0].changed();
      expect(first).toHaveBeenCalledOnce();
      expect(second).toHaveBeenCalledOnce();
      stopFirst();
      watches[0].changed();
      expect(first).toHaveBeenCalledOnce();
      expect(second).toHaveBeenCalledTimes(2);
      expect(watches[0].stopped).toBe(false);
      stopSecond();
      expect(watches[0].stopped).toBe(true);
    });

    it('goes on to the other listeners when one fails', () => {
      const error = vi.spyOn(console, 'error').mockImplementation(() => {});
      const { block, watches } = setup();
      const after = vi.fn();
      block.subscribe(() => {
        throw new Error('broken');
      });
      block.subscribe(after);
      watches[0].changed();
      expect(after).toHaveBeenCalledOnce();
      expect(error).toHaveBeenCalledOnce();
      error.mockRestore();
    });
  });
});
