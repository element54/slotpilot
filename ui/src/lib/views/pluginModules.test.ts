import { afterEach, describe, expect, it, vi } from 'vitest';
import type { PluginLogReport, Role } from '../api';
import type { BlockApi } from './blockApi';
import { blockEntry } from './blockEntries';
import { registerPackageEntries } from './directory';
import { ViewHosting } from './host';
import {
  PLUGIN_LOAD_DEADLINE_MS,
  PluginModules,
  placeOf,
  pluginBlockModule,
  publishedBlock,
  publishedView,
  type PluginModuleSource,
} from './pluginModules';
import type { ViewApi } from './viewApi';
import type { BuiltinBlockApi, BuiltinViewApi } from './viewContext.svelte';

const base = '/api/extensions/lap-board/v/0123abcd/';
const source: PluginModuleSource = {
  plugin: { id: 'lap-board/board', version: '1.0.0', settings: { club: 'Slot club' } },
  base,
  module: 'web/board.js',
};

/** The members of the view interface, as `ViewApi` has them. */
const viewMembers = [
  'api',
  'id',
  'snapshot',
  'status',
  'source',
  'replay',
  'preview',
  'connected',
  'area',
  'lanes',
  'log',
  'look',
  'speed',
  'ghost',
  'options',
  'plugin',
  'format',
  'has',
  'subscribe',
  'onAnnouncement',
].sort();

/** What a built-in view gets, as far as the tests read it: the interface,
 * and what only those built in get besides. */
function builtinView(login: Role | null = 'admin', preview = false) {
  const unsubscribe = vi.fn();
  const view = {
    api: 1,
    id: 'lap-board/board',
    snapshot: { elapsed_ms: 0 },
    status: null,
    source: 'live',
    replay: null,
    preview,
    connected: true,
    area: { width: 1600, height: 900 },
    lanes: { shown: [0], canChoose: false, choose() {} },
    log: [],
    look: {},
    speed: 'scale',
    ghost: null,
    options: {},
    plugin: source.plugin,
    format: {},
    has: vi.fn(() => false),
    subscribe: vi.fn(() => unsubscribe),
    onAnnouncement: vi.fn(() => unsubscribe),
    t: () => 'text',
    commands: { chaos: vi.fn() },
    login,
    track() {},
  };
  return view as unknown as BuiltinViewApi & BuiltinBlockApi;
}

/** A target that only counts what is done to it. */
const target = () => ({ replaceChildren: vi.fn() }) as unknown as HTMLElement;

/** Loaders with a fake `import()` and log. */
function setup(
  namespace: unknown | (() => Promise<unknown>) = { mount: vi.fn(() => ({ unmount() {} })) },
) {
  const importer = vi.fn((_url: string) =>
    typeof namespace === 'function'
      ? (namespace as () => Promise<unknown>)()
      : Promise.resolve(namespace),
  );
  const reports: [string, PluginLogReport][] = [];
  const report = vi.fn(async (id: string, entry: PluginLogReport) => {
    reports.push([id, entry]);
  });
  return { modules: new PluginModules(importer, report), importer, reports };
}

/** Lets what is waiting on settled promises run. */
const settled = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe('the published interface', () => {
  it('gives a view the interface and nothing else, read anew at every access', () => {
    const view = builtinView();
    const shown = publishedView(view);
    expect(Object.keys(shown).sort()).toEqual(viewMembers);
    for (const own of ['t', 'commands', 'login', 'track', 'image']) {
      expect(own in shown, own).toBe(false);
    }
    (view as { snapshot: unknown }).snapshot = { elapsed_ms: 1_000 };
    expect(shown.snapshot).toBe(view.snapshot);
    const listener = () => {};
    shown.subscribe(listener);
    expect(view.subscribe).toHaveBeenCalledWith(listener);
    expect(Object.isFrozen(shown)).toBe(true);
  });

  it("gives a block the block's interface and nothing else", () => {
    const block = { ...builtinView(), unit: 2, pluginData: null, image: '/x.png' };
    const shown = publishedBlock(block as unknown as BlockApi);
    expect(Object.keys(shown).sort()).toEqual([...viewMembers, 'pluginData', 'unit'].sort());
    expect(shown.unit).toBe(2);
    expect('image' in shown).toBe(false);
  });
});

describe('PluginModules', () => {
  it('loads a module from the address of its plugin and mounts it with the published interface', async () => {
    const mount = vi.fn(() => ({ unmount() {} }));
    const { modules, importer, reports } = setup({ mount });
    const view = builtinView();
    const loaded = await modules.view(source).load(view);
    expect(importer).toHaveBeenCalledWith(`${base}web/board.js`);
    const into = target();
    loaded.mount(into, view);
    const [givenTarget, given] = mount.mock.calls[0] as unknown as [HTMLElement, ViewApi];
    expect(givenTarget).toBe(into);
    expect(given).not.toBe(view);
    expect(Object.keys(given).sort()).toEqual(viewMembers);
    expect(given.plugin).toEqual(source.plugin);
    expect(reports).toEqual([]);
  });

  it('takes a default export with mount too', async () => {
    const mount = vi.fn(() => ({ unmount() {} }));
    const { modules } = setup({ default: { mount } });
    const loaded = await modules.block(source).load(builtinView());
    loaded.mount(target(), builtinView());
    expect(mount).toHaveBeenCalledTimes(1);
  });

  it('loads an address once, and gives the same module for the same source', async () => {
    const { modules, importer } = setup();
    expect(modules.view(source)).toBe(modules.view({ ...source }));
    expect(modules.block(source)).not.toBe(modules.view(source));
    await Promise.all([
      modules.view(source).load(builtinView()),
      modules.block(source).load(builtinView()),
      modules.load(base, 'web/board.js'),
    ]);
    expect(importer).toHaveBeenCalledTimes(1);
    await modules.load(base, 'web/other.js');
    expect(importer).toHaveBeenCalledTimes(2);
  });

  it('fails a module without mount, tells the log, and loads it anew when asked again', async () => {
    const { modules, importer, reports } = setup({ render() {} });
    const view = builtinView();
    await expect(modules.view(source).load(view)).rejects.toThrow(
      'web/board.js exports no function mount',
    );
    expect(reports).toEqual([
      [
        'lap-board/board',
        {
          level: 'error',
          text: 'web/board.js: load failed: TypeError: web/board.js exports no function mount',
          file: 'web/board.js',
        },
      ],
    ]);
    await expect(modules.view(source).load(view)).rejects.toThrow();
    expect(importer).toHaveBeenCalledTimes(2);
    // The same error once per page.
    expect(reports).toHaveLength(1);
  });

  it('fails a module that does not load', async () => {
    const { modules, reports } = setup(() => Promise.reject(new TypeError('Failed to fetch')));
    await expect(modules.block(source).load(builtinView())).rejects.toThrow('Failed to fetch');
    expect(reports[0][1].text).toBe('web/board.js: load failed: TypeError: Failed to fetch');
  });

  it('fails a module that takes longer than the deadline', async () => {
    vi.useFakeTimers();
    const { modules, reports } = setup(() => new Promise(() => {}));
    const loading = modules.view(source).load(builtinView());
    const failed = expect(loading).rejects.toThrow('web/board.js did not load within 5 s');
    await vi.advanceTimersByTimeAsync(PLUGIN_LOAD_DEADLINE_MS - 1);
    expect(reports).toEqual([]);
    await vi.advanceTimersByTimeAsync(1);
    await failed;
    expect(reports).toHaveLength(1);
  });

  it('tells the log what mount throws, with its file and line, and the frame fails the view', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const error = new Error('boom');
    error.stack = `Error: boom\n    at mount (http://slot.local:8080${base}web/parts/rows.js:12:7)\n    at x (http://slot.local:8080/assets/index.js:1:1)`;
    const { modules, reports } = setup({
      mount() {
        throw error;
      },
    });
    const host = new ViewHosting<BuiltinViewApi>(target());
    host.show(modules.view(source), builtinView());
    await settled();
    expect(host.state).toBe('failed');
    expect(reports).toEqual([
      [
        'lap-board/board',
        {
          level: 'error',
          text: 'web/board.js: mount failed: Error: boom',
          file: 'web/parts/rows.js',
          line: 12,
          column: 7,
        },
      ],
    ]);
  });

  it('fails a mount that gives no handle', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { modules, reports } = setup({ mount: () => undefined });
    const host = new ViewHosting<BuiltinBlockApi>(target());
    host.show(modules.block(source), builtinView());
    await settled();
    expect(host.state).toBe('failed');
    expect(reports[0][1].text).toBe(
      'web/board.js: mount failed: TypeError: mount of web/board.js returned no handle with unmount',
    );
  });

  /** A view whose `subscribe` and `onAnnouncement` give a stop of their
   * own for each listener, counting what is still listening. */
  function countingView() {
    const view = builtinView();
    const listening = new Set<number>();
    let next = 0;
    const add = () => {
      const id = next++;
      listening.add(id);
      return vi.fn(() => void listening.delete(id));
    };
    Object.assign(view, { subscribe: vi.fn(add), onAnnouncement: vi.fn(add) });
    return { view, listening };
  }

  it('ends the listeners a module left behind when it unmounts', async () => {
    const { modules } = setup({
      mount: (_target: HTMLElement, api: ViewApi) => {
        api.subscribe(() => {});
        api.subscribe(() => {});
        api.onAnnouncement(() => {});
        return { unmount() {} };
      },
    });
    const { view, listening } = countingView();
    const loaded = await modules.view(source).load(view);
    const handle = loaded.mount(target(), view);
    expect(listening.size).toBe(3);
    handle.unmount();
    expect(listening.size).toBe(0);
  });

  it('ends a listener once, also one the module ended itself', async () => {
    const stops: (() => void)[] = [];
    const { modules } = setup({
      mount: (_target: HTMLElement, api: ViewApi) => {
        const stop = api.subscribe(() => {});
        return {
          unmount() {
            stop();
            stop();
          },
        };
      },
    });
    const { view } = countingView();
    vi.mocked(view.subscribe).mockImplementation(() => {
      const stop = vi.fn();
      stops.push(stop);
      return stop;
    });
    const loaded = await modules.view(source).load(view);
    loaded.mount(target(), view).unmount();
    expect(stops).toHaveLength(1);
    expect(stops[0]).toHaveBeenCalledTimes(1);
  });

  it('ends the listeners also when unmount throws', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { modules } = setup({
      mount: (_target: HTMLElement, api: ViewApi) => {
        api.onAnnouncement(() => {});
        return {
          unmount() {
            throw new RangeError('stuck');
          },
        };
      },
    });
    const { view, listening } = countingView();
    const loaded = await modules.view(source).load(view);
    const handle = loaded.mount(target(), view);
    expect(() => handle.unmount()).toThrow(RangeError);
    expect(listening.size).toBe(0);
  });

  it('keeps no listener a module adds after it was unmounted', async () => {
    let late: ViewApi | null = null;
    const { modules } = setup({
      mount: (_target: HTMLElement, api: ViewApi) => {
        late = api;
        return { unmount() {} };
      },
    });
    const { view, listening } = countingView();
    const loaded = await modules.view(source).load(view);
    loaded.mount(target(), view).unmount();
    const stop = late!.subscribe(() => {});
    late!.onAnnouncement(() => {});
    expect(listening.size).toBe(0);
    expect(() => stop()).not.toThrow();
  });

  it('ends only the listeners of the mount that ends', async () => {
    const { modules } = setup({
      mount: (_target: HTMLElement, api: ViewApi) => {
        api.subscribe(() => {});
        return { unmount() {} };
      },
    });
    const { view, listening } = countingView();
    const loaded = await modules.block(source).load(view);
    const first = loaded.mount(target(), view);
    loaded.mount(target(), view);
    first.unmount();
    expect(listening.size).toBe(1);
  });

  it('tells the log what unmount throws', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    const { modules, reports } = setup({
      mount: () => ({
        unmount() {
          throw new RangeError('stuck');
        },
      }),
    });
    const host = new ViewHosting<BuiltinViewApi>(target());
    host.show(modules.view(source), builtinView());
    await settled();
    host.clear();
    expect(reports[0][1].text).toBe('web/board.js: unmount failed: RangeError: stuck');
  });

  it('tells the log only when an administrator is logged in, never in a preview', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    for (const [login, preview] of [
      [null, false],
      ['race_control', false],
      ['admin', true],
    ] as const) {
      const { modules, reports } = setup({ render() {} });
      await expect(modules.view(source).load(builtinView(login, preview))).rejects.toThrow();
      const host = new ViewHosting<BuiltinViewApi>(target());
      host.show(modules.view(source), builtinView(login, preview));
      await settled();
      expect(host.state).toBe('failed');
      expect(reports, `${login} ${preview}`).toEqual([]);
    }
  });

  it('never fails for a log that cannot be written', async () => {
    const importer = () => Promise.resolve({});
    const modules = new PluginModules(importer, () => Promise.reject(new Error('offline')));
    await expect(modules.view(source).load(builtinView())).rejects.toThrow('exports no function');
  });
});

describe('where an error happened', () => {
  it("finds the first place in the plugin's files on the stack, as a path in the package", () => {
    const error = new Error('x');
    error.stack = `Error: x\n    at a (http://h/assets/app.js:3:4)\n    at b (http://h${base}web/board.js:5:9)`;
    expect(placeOf(error, base, 'web/board.js')).toEqual({
      file: 'web/board.js',
      line: 5,
      column: 9,
    });
    // As other browsers write it.
    error.stack = `b@http://h${base}web/lib/x.mjs:40:2\n`;
    expect(placeOf(error, base, 'web/board.js')).toEqual({
      file: 'web/lib/x.mjs',
      line: 40,
      column: 2,
    });
  });

  it('names the module without a line otherwise', () => {
    expect(placeOf(new SyntaxError('Unexpected token'), base, 'web/board.js')).toEqual({
      file: 'web/board.js',
    });
    expect(placeOf('a string', base, 'web/board.js')).toEqual({ file: 'web/board.js' });
  });
});

describe('the modules of the blocks of plugins', () => {
  afterEach(() => registerPackageEntries({ layouts: [] }));

  it('are those of the blocks in the directory, none for another type', () => {
    const { modules } = setup();
    registerPackageEntries({
      layouts: [],
      plugins: [
        {
          id: 'lap-board/board',
          name: 'Lap board',
          version: '1.0.0',
          api: 1,
          features: [],
          checksum: '0123abcd',
          base,
          settings: { club: 'Slot club' },
          views: [],
          blocks: [
            {
              type: 'lap-board/board.laps',
              name: 'laps',
              title: 'Laps',
              module: 'web/board.js',
              size: { min: [1, 1], preferred: [3, 2] },
              lanes: true,
              settings: [],
            },
          ],
        },
      ],
    });
    expect(blockEntry('lap-board/board.laps')?.source).toEqual(source);
    expect(pluginBlockModule('lap-board/board.laps', modules)).toBe(modules.block(source));
    expect(pluginBlockModule('lap-board/board.other', modules)).toBeNull();
    expect(pluginBlockModule('clock', modules)).toBeNull();
  });
});
