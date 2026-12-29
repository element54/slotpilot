import { describe, expect, it, vi } from 'vitest';
import type { Component } from 'svelte';
import { translate, type MessageKey } from '../lib/i18n';
import type { Role } from '../lib/api';
import type { Announcement, ClientMessage, Snapshot } from '../lib/protocol';
import { builtinLayout } from '../lib/blockLayouts/builtin';
import { BlockContext } from '../lib/views/blockContext.svelte';
import { registerPackageEntries, viewEntry } from '../lib/views/directory';
import { starterLayout } from '../lib/blockLayouts/format';
import type { LayoutDetail } from '../lib/api';
import { heardEvents } from '../lib/views/announce';
import type { LogEntry } from '../lib/views/events';
import type { GhostSetup } from '../lib/views/ghost';
import { heardLog } from '../lib/views/host';
import type { ViewArea } from '../lib/views/viewApi';
import { ViewContext, type RaceControl, type ViewSources } from '../lib/views/viewContext.svelte';
import { builtinViewId, builtinViewNames, type BuiltinViewName } from '../lib/views/viewIds';
import { pluginModules } from '../lib/views/pluginModules';
import { builtinModules, builtinView, viewModule, type BuiltinViewModule } from './builtinViews';
import { getters, svelteView, type SvelteMounting } from './mounting';
import BracketScreen from './BracketScreen.svelte';
import ChaosView from './ChaosView.svelte';
import LayoutView from './LayoutView.svelte';
import PhoneView from './PhoneView.svelte';
import { builtinBlocks } from './builtinBlocks';
import TowerSide from './blocks/TowerSide.svelte';
import TvFooter from './blocks/TvFooter.svelte';

/** A snapshot told apart by its clock, of a race that runs; it is handed
 * on as it is. */
const snapshot = (elapsed_ms: number) =>
  ({
    elapsed_ms,
    state: 'running',
    start_lights: null,
    chaos_switches: [],
    track: { lanes: [] },
  }) as unknown as Snapshot;

/** What the frame holds, changeable by the test. */
function frame() {
  return {
    snapshot: snapshot(0),
    lanes: [0, 1] as readonly number[],
    log: [] as LogEntry[],
    language: 'en' as 'de' | 'en',
    trackLogo: '/api/track/logo' as string | null,
    showLogo: true,
    speed: 'scale' as 'off' | 'real' | 'scale',
    ghost: null as GhostSetup | null,
    source: 'live' as 'live' | 'replay' | 'sample',
    preview: false,
    canChoose: false,
    role: null as Role | null,
    raceControl: null as RaceControl | null,
    lost: false,
    sent: [] as ClientMessage[],
    chosen: 0,
  };
}

/** A view context over `shown`, as the frame makes it. */
function contextOf(shown: ReturnType<typeof frame>) {
  const sources: ViewSources = {
    id: () => 'tv',
    snapshot: () => shown.snapshot,
    status: () => null,
    source: () => shown.source,
    preview: () => shown.preview,
    connected: () => true,
    area: () => ({ width: 1280, height: 720 }) as ViewArea,
    lanes: () => shown.lanes,
    canChoose: () => shown.canChoose,
    chooseLanes: () => void shown.chosen++,
    log: () => shown.log,
    scheme: () => 'dark',
    language: () => shown.language,
    revision: () => '',
    logo: () => null,
    trackLogo: () => shown.trackLogo,
    showLogo: () => shown.showLogo,
    speed: () => shown.speed,
    ghost: () => shown.ghost,
    settings: () => [],
    options: () => ({}),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
    commands: {
      role: () => shown.role,
      raceControl: () => shown.raceControl,
      error: () => null,
      lost: () => shown.lost,
      send: (message) => shown.sent.push(message),
    },
  };
  return new ViewContext(sources);
}

/** Svelte's mount and unmount as far as the adapter calls them, recording
 * what was mounted with what. */
function fakeSvelte() {
  const mounted: {
    component: unknown;
    target: unknown;
    props: Record<string, unknown>;
    instance: object;
  }[] = [];
  const unmounted: object[] = [];
  const svelte = {
    mount: (component: unknown, options: { target: unknown; props: Record<string, unknown> }) => {
      const instance = {};
      mounted.push({ component, target: options.target, props: options.props, instance });
      return instance;
    },
    unmount: (instance: object) => {
      unmounted.push(instance);
      return Promise.resolve();
    },
  } as unknown as SvelteMounting;
  return { svelte, mounted, unmounted };
}

const target = {} as HTMLElement;

/** The props each design read as a child of the frame. */
const propsOf: Record<BuiltinViewName, string[]> = {
  // Its layout and the view's interface: its blocks have their props.
  tv: ['layout', 'view'],
  tower: ['layout', 'view'],
  cockpit: ['layout', 'view'],
  columns: ['layout', 'view'],
  sport: ['layout', 'view'],
  chrono: ['layout', 'view'],
  vintage: ['layout', 'view'],
  boards: ['layout', 'view'],
  phone: [
    'snapshot',
    'lanes',
    'speed',
    't',
    'ghost',
    'trackLogo',
    'showLogo',
    'replay',
    'buttons',
    'toggleHeld',
    'error',
    'onchaos',
    'ontoggle',
    'onchangelanes',
  ],
  chaos: ['snapshot', 't', 'replay', 'onchaos', 'commands', 'recovery', 'lost'],
  bracket: ['snapshot', 'vintage', 'trackLogo', 'showLogo', 'footer', 't'],
};

describe('getters', () => {
  it('reads each value anew at every access', () => {
    let value = 1;
    const props = getters({ value: () => value });
    expect(props.value).toBe(1);
    value = 2;
    expect(props.value).toBe(2);
    expect(Object.keys(props)).toEqual(['value']);
  });
});

describe('svelteView', () => {
  it('mounts the component in the target with the props of the interface, and unmounts it', () => {
    const { svelte, mounted, unmounted } = fakeSvelte();
    const view = contextOf(frame());
    const props = vi.fn(() => ({ answer: 42 }));
    const component = (() => {}) as unknown as Component<{ answer: number }>;
    const handle = svelteView(component, props, svelte).mount(target, view);
    expect(props).toHaveBeenCalledWith(view);
    expect(mounted).toEqual([
      { component, target, props: { answer: 42 }, instance: mounted[0].instance },
    ]);
    expect(unmounted).toEqual([]);
    handle.unmount();
    expect(unmounted).toEqual([mounted[0].instance]);
  });
});

describe('the built-in views', () => {
  it('mounts every view built in, by its id', () => {
    const { svelte } = fakeSvelte();
    const modules = builtinModules(svelte);
    expect([...modules.keys()].sort()).toEqual(builtinViewNames.map(builtinViewId).sort());
    for (const name of builtinViewNames) {
      expect(builtinView(builtinViewId(name)), name).not.toBeNull();
    }
    expect(builtinView('no-such-view')).toBeNull();
  });

  it('gives each design the props it read as a child of the frame', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinModules(svelte);
    for (const [name, props] of Object.entries(propsOf)) {
      modules.get(builtinViewId(name as BuiltinViewName))!.mount(target, contextOf(frame()));
      expect(Object.keys(mounted.at(-1)!.props).sort(), name).toEqual([...props].sort());
    }
    expect(mounted.map((each) => each.component)).toEqual(
      expect.arrayContaining([LayoutView, PhoneView, ChaosView, BracketScreen]),
    );
  });

  it('hands on what the interface reads now, without copies', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinModules(svelte);
    const shown = frame();
    const view = contextOf(shown);
    modules.get(builtinViewId('phone'))!.mount(target, view);
    modules.get(builtinViewId('bracket'))!.mount(target, view);
    const [phone, bracket] = mounted.map((each) => each.props);
    expect(phone.snapshot).toBe(shown.snapshot);
    expect(phone.lanes).toBe(shown.lanes);
    expect(phone.speed).toBe('scale');
    expect(phone.ghost).toBeNull();
    expect(phone.trackLogo).toBe('/api/track/logo');
    expect(phone.showLogo).toBe(true);
    expect(bracket.trackLogo).toBe('/api/track/logo');
    expect(bracket.showLogo).toBe(true);
    const t = phone.t as (key: MessageKey) => string;
    expect(t('view.design.tv')).toBe(translate('en', 'view.design.tv'));

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.log = [{ id: 0, at_ms: 4_000, text: 'Fastest lap' }];
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.speed = 'off';
    shown.ghost = { source: 'record', laps: null } as GhostSetup;
    shown.language = 'de';

    expect(phone.snapshot).toBe(shown.snapshot);
    expect(phone.lanes).toBe(shown.lanes);
    expect(phone.speed).toBe('off');
    expect(phone.ghost).toBe(shown.ghost);
    expect(phone.trackLogo).toBeNull();
    expect(phone.showLogo).toBe(false);
    expect(bracket.snapshot).toBe(shown.snapshot);
    expect(bracket.trackLogo).toBeNull();
    expect(bracket.showLogo).toBe(false);
    // The same function, which reads the language at each call.
    expect(phone.t).toBe(t);
    expect(bracket.t).toBe(t);
    expect(t('view.design.tv')).toBe(translate('de', 'view.design.tv'));
  });

  it('draws the TV big screen, the tower, the cockpit, its columns, the sports gauges, the chronograph, the vintage board and the lane boards as their layouts from the directory, with the interface they are given', () => {
    for (const name of [
      'tv',
      'tower',
      'cockpit',
      'columns',
      'sport',
      'chrono',
      'vintage',
      'boards',
    ] as const) {
      const { svelte, mounted } = fakeSvelte();
      const view = contextOf(frame());
      builtinModules(svelte).get(builtinViewId(name))!.mount(target, view);
      const [{ component, props }] = mounted;
      expect(component, name).toBe(LayoutView);
      expect(props.layout, name).toBe(builtinLayout(name));
      expect(props.layout, name).toBe(viewEntry(builtinViewId(name))!.layout);
      expect(props.view, name).toBe(view);
    }
  });

  it('draws the layout of a package as its entry has it, with the interface it is given', () => {
    const detail = {
      id: 'club-tv',
      name: 'Club TV',
      version: '1.0.0',
      enabled: true,
      layout: starterLayout(),
      files: { 'images/club.svg': '/api/extensions/club-tv/files/images/club.svg?v=1' },
    } as unknown as LayoutDetail;
    registerPackageEntries({ layouts: [detail] });
    try {
      const entry = viewEntry('club-tv')!;
      const { svelte, mounted } = fakeSvelte();
      const view = contextOf(frame());
      (viewModule(entry, svelte) as BuiltinViewModule).mount(target, view);
      const [{ component, props }] = mounted;
      expect(component).toBe(LayoutView);
      expect(props.layout).toEqual(starterLayout());
      expect(props.layout).toBe(entry.layoutPackage!.layout);
      expect(props.files).toBe(entry.layoutPackage!.files);
      expect(props.view).toBe(view);
      expect(viewModule(viewEntry(builtinViewId('tower'))!)).toBe(
        builtinView(builtinViewId('tower')),
      );
    } finally {
      registerPackageEntries({ layouts: [] });
    }
  });

  it("gives a plugin's view its own module, loaded when first shown", () => {
    const base = '/api/extensions/lap-board/v/abc/';
    registerPackageEntries({
      layouts: [],
      plugins: [
        {
          id: 'lap-board',
          name: 'Lap board',
          version: '1.0.0',
          api: 1,
          features: [],
          checksum: 'abc',
          base,
          settings: {},
          views: [
            {
              id: 'lap-board',
              title: 'Lap board',
              module: 'web/board.js',
              shape: 'wide',
              lanes: true,
              settings: [],
            },
          ],
          blocks: [],
        },
      ],
    });
    try {
      const entry = viewEntry('lap-board')!;
      const module = viewModule(entry);
      expect(module).toBe(pluginModules.view(entry.pluginView!));
      expect(module).not.toHaveProperty('mount');
    } finally {
      registerPackageEntries({ layouts: [] });
    }
  });

  it("shows in the log of the TV big screen's foot and the tower's column the race events the frame heard", () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinModules(svelte);
    const shown = frame();
    const view = contextOf(shown);
    const announced: string[] = [];
    view.onAnnouncement((each) => announced.push(`${each.event.kind} ${each.text}`));
    modules.get(builtinViewId('tv'))!.mount(target, view);
    modules.get(builtinViewId('tower'))!.mount(target, view);
    // The TV's foot and the tower's column, mounted as their layouts mount
    // them, over the interface each view was given.
    const blockIn = (drawn: { view: typeof view }) =>
      new BlockContext(drawn.view, {
        area: () => drawn.view.area,
        unit: () => 1.2,
        settings: () => [],
        options: () => ({}),
      });
    const [tvDrawn, towerDrawn] = mounted.map((each) => each.props as { view: typeof view });
    builtinBlocks(svelte).get('footer')!.mount(target, blockIn(tvDrawn));
    builtinBlocks(svelte).get('tower-side')!.mount(target, blockIn(towerDrawn));
    expect(mounted.map((each) => each.component)).toEqual([
      LayoutView,
      LayoutView,
      TvFooter,
      TowerSide,
    ]);
    const [tv, tower] = [mounted[2].props, mounted[3].props];

    // As the frame hears race events: its log, then the view's listeners.
    let next = 0;
    const hear = (events: Announcement[], atMs: number) => {
      const heard = heardEvents(events, {
        lanes: [0, 1],
        atMs,
        nextId: () => next++,
        text: (event) =>
          event.kind === 'fastest_lap' ? `Fastest lap, lane ${event.lane + 1}` : null,
        sound: () => null,
      });
      shown.log = heardLog(shown.log, heard);
      view.announce(heard.heard);
    };

    hear([{ kind: 'race_started' }], 0);
    expect(tv.log).toEqual([]);
    hear(
      [
        { kind: 'fastest_lap', lane: 0, time_ms: 4_100 },
        { kind: 'fastest_lap', lane: 3, time_ms: 4_000 },
      ],
      4_100,
    );
    hear([{ kind: 'fastest_lap', lane: 1, time_ms: 4_050 }], 8_200);
    expect(tv.log).toEqual([
      { id: 1, at_ms: 8_200, text: 'Fastest lap, lane 2' },
      { id: 0, at_ms: 4_100, text: 'Fastest lap, lane 1' },
    ]);
    expect(tower.log).toBe(tv.log);
    expect(announced).toEqual([
      'race_started null',
      'fastest_lap Fastest lap, lane 1',
      'fastest_lap Fastest lap, lane 2',
    ]);

    hear([{ kind: 'race_started' }], 0);
    expect(tv.log).toEqual([]);
  });
});

describe('the phone, the chaos button and the bracket', () => {
  /** `name` mounted over a frame, with the props it was given. */
  function mounted(name: BuiltinViewName, shown = frame()) {
    const { svelte, mounted } = fakeSvelte();
    builtinModules(svelte).get(builtinViewId(name))!.mount(target, contextOf(shown));
    return { props: mounted[0].props, shown };
  }
  const buttons = (() => {}) as unknown as RaceControl;

  it('lets the chaos button call chaos without a login, never in a replay or a preview', () => {
    const { props, shown } = mounted('chaos');
    expect(props.replay).toBe(false);
    (props.onchaos as () => void)();
    expect(shown.sent).toEqual([{ type: 'chaos' }]);

    shown.source = 'replay';
    expect(props.replay).toBe(true);
    (props.onchaos as () => void)();
    shown.source = 'live';
    shown.preview = true;
    (props.onchaos as () => void)();
    expect(shown.sent).toEqual([{ type: 'chaos' }]);
  });

  it("puts race control's buttons in place of the chaos button and at the bracket's bottom while they show", () => {
    const chaos = mounted('chaos');
    const bracket = mounted('bracket');
    expect(chaos.props.commands).toBeUndefined();
    expect(bracket.props.footer).toBeUndefined();
    expect(bracket.props.vintage).toBe(false);
    expect(bracket.props.trackLogo).toBe('/api/track/logo');
    expect(bracket.props.showLogo).toBe(true);

    chaos.shown.raceControl = buttons;
    bracket.shown.raceControl = buttons;
    expect(chaos.props.commands).toBe(buttons);
    expect(bracket.props.footer).toBe(buttons);

    chaos.shown.preview = true;
    expect(chaos.props.commands).toBeUndefined();
  });

  it('tells the chaos button whether a run waits to be recovered and the connection is lost', () => {
    const { props, shown } = mounted('chaos');
    expect(props.recovery).toBe(false);
    expect(props.lost).toBe(false);
    shown.lost = true;
    expect(props.lost).toBe(true);
  });

  it('gives the phone chaos for everyone and pause and resume for race control', () => {
    const { props, shown } = mounted('phone');
    expect(props.buttons).toEqual({ chaos: true, toggle: null });
    (props.onchaos as () => void)();
    (props.ontoggle as () => void)();
    expect(shown.sent).toEqual([{ type: 'chaos' }]);

    shown.role = 'race_control';
    expect(props.buttons).toEqual({ chaos: true, toggle: 'pause' });
    expect(props.toggleHeld).toBeNull();
    (props.ontoggle as () => void)();
    expect(shown.sent).toEqual([{ type: 'chaos' }, { type: 'pause' }]);
  });

  it('lets the phone open the lane choice only when the frame lets it', () => {
    const { props, shown } = mounted('phone');
    expect(props.onchangelanes).toBeNull();
    shown.canChoose = true;
    const choose = props.onchangelanes as () => void;
    expect(choose).toBeTypeOf('function');
    expect(props.onchangelanes).toBe(choose);
    choose();
    expect(shown.chosen).toBe(1);
  });
});
