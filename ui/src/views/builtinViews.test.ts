import { describe, expect, it, vi } from 'vitest';
import type { Component } from 'svelte';
import { translate, type MessageKey } from '../lib/i18n';
import type { Announcement, Snapshot } from '../lib/protocol';
import { heardEvents } from '../lib/views/announce';
import type { LogEntry } from '../lib/views/events';
import type { GhostSetup } from '../lib/views/ghost';
import { heardLog } from '../lib/views/host';
import type { ViewArea } from '../lib/views/viewApi';
import { ViewContext, type ViewSources } from '../lib/views/viewContext.svelte';
import { builtinViewId, builtinViewNames, type BuiltinViewName } from '../lib/views/viewIds';
import {
  builtinModules,
  builtinView,
  getters,
  svelteView,
  type SvelteMounting,
} from './builtinViews';
import TvView from './TvView.svelte';

/** A snapshot told apart by its clock; it is handed on as it is. */
const snapshot = (elapsed_ms: number) => ({ elapsed_ms }) as Snapshot;

/** What the frame holds, changeable by the test. */
function frame() {
  return {
    snapshot: snapshot(0),
    lanes: [0, 1] as readonly number[],
    log: [] as LogEntry[],
    language: 'en' as 'de' | 'en',
    trackLogo: '/api/track/logo' as string | null,
    speed: 'scale' as 'off' | 'real' | 'scale',
    ghost: null as GhostSetup | null,
  };
}

/** A view context over `shown`, as the frame makes it. */
function contextOf(shown: ReturnType<typeof frame>) {
  const sources: ViewSources = {
    id: () => 'tv',
    snapshot: () => shown.snapshot,
    status: () => null,
    source: () => 'live',
    preview: () => false,
    connected: () => true,
    area: () => ({ width: 1280, height: 720 }) as ViewArea,
    lanes: () => shown.lanes,
    canChoose: () => false,
    chooseLanes: () => {},
    log: () => shown.log,
    scheme: () => 'dark',
    language: () => shown.language,
    revision: () => '',
    logo: () => null,
    trackLogo: () => shown.trackLogo,
    speed: () => shown.speed,
    ghost: () => shown.ghost,
    settings: () => [],
    options: () => ({}),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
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
const propsOf: Partial<Record<BuiltinViewName, string[]>> = {
  tv: ['snapshot', 'lanes', 'speed', 't', 'trackLogo', 'log'],
  tower: ['snapshot', 'lanes', 'speed', 't', 'trackLogo', 'log'],
  cockpit: ['snapshot', 'lanes', 'speed', 't', 'ghost'],
  columns: ['snapshot', 'lanes', 'speed', 't', 'ghost'],
  sport: ['snapshot', 'lanes', 'speed', 't', 'trackLogo'],
  chrono: ['snapshot', 'lanes', 'speed', 't', 'trackLogo'],
  vintage: ['snapshot', 'lanes', 'speed', 't', 'trackLogo'],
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
  it('mounts the seven designs that show lanes on a big screen, by their ids', () => {
    const { svelte } = fakeSvelte();
    const modules = builtinModules(svelte);
    const hosted = builtinViewNames.filter((name) => modules.has(builtinViewId(name)));
    expect(hosted).toEqual(['tv', 'tower', 'cockpit', 'columns', 'sport', 'chrono', 'vintage']);
    for (const name of builtinViewNames) {
      expect(builtinView(builtinViewId(name)) !== null, name).toBe(hosted.includes(name));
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
    expect(mounted[0].component).toBe(TvView);
  });

  it('hands on what the interface reads now, without copies', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinModules(svelte);
    const shown = frame();
    const view = contextOf(shown);
    modules.get(builtinViewId('tv'))!.mount(target, view);
    modules.get(builtinViewId('cockpit'))!.mount(target, view);
    const [tv, cockpit] = mounted.map((each) => each.props);
    expect(tv.snapshot).toBe(shown.snapshot);
    expect(tv.lanes).toBe(shown.lanes);
    expect(tv.trackLogo).toBe('/api/track/logo');
    expect(tv.speed).toBe('scale');
    expect(cockpit.ghost).toBeNull();
    const t = tv.t as (key: MessageKey) => string;
    expect(t('view.design.tv')).toBe(translate('en', 'view.design.tv'));

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.log = [{ id: 0, at_ms: 4_000, text: 'Fastest lap' }];
    shown.trackLogo = null;
    shown.speed = 'off';
    shown.ghost = { source: 'record', laps: null } as GhostSetup;
    shown.language = 'de';

    expect(tv.snapshot).toBe(shown.snapshot);
    expect(tv.lanes).toBe(shown.lanes);
    expect(tv.log).toBe(shown.log);
    expect(tv.trackLogo).toBeNull();
    expect(tv.speed).toBe('off');
    expect(cockpit.ghost).toBe(shown.ghost);
    // The same function, which reads the language at each call.
    expect(tv.t).toBe(t);
    expect(t('view.design.tv')).toBe(translate('de', 'view.design.tv'));
  });

  it('shows in the log of the TV and the tower the race events the frame heard', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinModules(svelte);
    const shown = frame();
    const view = contextOf(shown);
    const announced: string[] = [];
    view.onAnnouncement((each) => announced.push(`${each.event.kind} ${each.text}`));
    modules.get(builtinViewId('tv'))!.mount(target, view);
    modules.get(builtinViewId('tower'))!.mount(target, view);
    const [tv, tower] = mounted.map((each) => each.props);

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
