import { afterEach, describe, expect, it, vi } from 'vitest';
import { designValues, extensionApi } from '../designValues';
import type { FormDescription } from '../form/described';
import { translate, type MessageKey } from '../i18n';
import type { Role } from '../api';
import type { ClientMessage, DeviceStatus, ErrorCode, Snapshot, Status } from '../protocol';
import { VIEW_API, type ViewAnnouncement, type ViewLogEntry } from './viewApi';
import {
  blockCommands,
  ViewContext,
  type RaceControl,
  type ViewSources,
  type Watch,
} from './viewContext.svelte';

/** A snapshot told apart by its clock; the view hands it on as it is. */
const snapshot = (elapsed_ms: number) => ({ elapsed_ms }) as Snapshot;

/** What the frame would give, changeable by the test. */
function frame() {
  return {
    id: 'tv',
    snapshot: snapshot(0),
    status: null as Status | null,
    source: 'live' as 'live' | 'replay' | 'sample',
    preview: false,
    connected: true,
    area: { width: 1280, height: 720 },
    lanes: [0, 1] as readonly number[],
    canChoose: false,
    log: [] as ViewLogEntry[],
    scheme: 'dark' as 'light' | 'dark',
    language: 'en' as 'de' | 'en',
    revision: 'dark  3 0',
    logo: null as string | null,
    trackLogo: '/api/track/logo' as string | null,
    showLogo: true,
    speed: 'scale' as 'off' | 'real' | 'scale',
    settings: [] as FormDescription,
    options: {} as Record<string, string>,
    role: null as Role | null,
    raceControl: null as RaceControl | null,
    error: null as ErrorCode | null,
    lost: false,
  };
}

/** The sources of `shown`, with the names of those read since the last
 * `reads.length = 0`. */
function sourcesOf(shown: ReturnType<typeof frame>, more: Partial<ViewSources> = {}) {
  const reads: string[] = [];
  const read =
    <K extends keyof ReturnType<typeof frame>>(key: K) =>
    () => {
      reads.push(key);
      return shown[key];
    };
  const chosen = vi.fn();
  const sent: ClientMessage[] = [];
  const sources: ViewSources = {
    id: read('id'),
    snapshot: read('snapshot'),
    status: read('status'),
    source: read('source'),
    preview: read('preview'),
    connected: read('connected'),
    area: read('area'),
    lanes: read('lanes'),
    canChoose: read('canChoose'),
    chooseLanes: chosen,
    log: read('log'),
    scheme: read('scheme'),
    language: read('language'),
    revision: read('revision'),
    logo: read('logo'),
    trackLogo: read('trackLogo'),
    showLogo: read('showLogo'),
    speed: read('speed'),
    ghost: () => null,
    settings: read('settings'),
    options: read('options'),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
    commands: {
      role: () => shown.role,
      raceControl: () => shown.raceControl,
      error: () => shown.error,
      lost: () => shown.lost,
      send: (message) => sent.push(message),
    },
    ...more,
  };
  return { sources, reads, chosen, sent };
}

/** A watch that runs nothing by itself: the test calls `changed` for a
 * change, as the effect would. */
function fakeWatch() {
  const watches: { read: () => void; changed: () => void; stopped: boolean }[] = [];
  const watch: Watch = (read, changed) => {
    const one = { read, changed, stopped: false };
    watches.push(one);
    read();
    return () => (one.stopped = true);
  };
  return { watch, watches };
}

afterEach(() => vi.restoreAllMocks());

describe('ViewContext', () => {
  it('has the one version of the extension interface', () => {
    const view = new ViewContext(sourcesOf(frame()).sources);
    expect(view.api).toBe(extensionApi);
    expect(VIEW_API).toBe(extensionApi);
  });

  it('follows its sources, handing on the snapshot, the log and the area as they are', () => {
    const shown = frame();
    const { sources, chosen } = sourcesOf(shown);
    const view = new ViewContext(sources);
    expect(view.snapshot).toBe(shown.snapshot);
    expect(view.id).toBe('tv');
    expect(view.lanes.shown).toEqual([0, 1]);
    expect(view.look.trackLogo).toBe('/api/track/logo');
    expect(view.t('view.design.tv')).toBe(translate('en', 'view.design.tv'));

    shown.snapshot = snapshot(1_000);
    shown.log = [{ id: 0, at_ms: 1_000, text: 'Fastest lap' }];
    shown.area = { width: 390, height: 844 };
    shown.status = { revision: 1 } as unknown as Status;
    shown.source = 'replay';
    shown.preview = true;
    shown.connected = false;
    shown.lanes = [2];
    shown.canChoose = true;
    shown.scheme = 'light';
    shown.language = 'de';
    shown.revision = 'light club 4 0';
    shown.logo = '/api/extensions/club/files/logo.svg';
    shown.trackLogo = null;
    shown.speed = 'off';

    expect(view.snapshot).toBe(shown.snapshot);
    expect(view.log).toBe(shown.log);
    expect(view.area).toBe(shown.area);
    expect(view.area).toEqual({ width: 390, height: 844 });
    expect(view.status).toBe(shown.status);
    expect(view.source).toBe('replay');
    expect(view.preview).toBe(true);
    expect(view.connected).toBe(false);
    expect(view.lanes.shown).toBe(shown.lanes);
    expect(view.lanes.canChoose).toBe(true);
    expect(view.look).toMatchObject({
      scheme: 'light',
      language: 'de',
      revision: 'light club 4 0',
      logo: '/api/extensions/club/files/logo.svg',
      trackLogo: null,
    });
    expect(view.speed).toBe('off');
    expect(view.ghost).toBeNull();
    expect(view.t('view.design.tv')).toBe(translate('de', 'view.design.tv'));

    view.lanes.choose();
    expect(chosen).toHaveBeenCalledOnce();
  });

  it('says how a replay plays, none for the race', () => {
    const shown = frame();
    let replay: { paused: boolean; speed: number } | null = null;
    const view = new ViewContext(sourcesOf(shown, { replay: () => replay }).sources);
    expect(view.replay).toBeNull();
    replay = { paused: true, speed: 4 };
    expect(view.replay).toBe(replay);
    expect(new ViewContext(sourcesOf(shown).sources).replay).toBeNull();
  });

  it('names the plugin the view is of, none for a view built in', () => {
    const plugin = { id: 'lap-board', version: '1.0.0', settings: { club: 'Slot club' } };
    const view = new ViewContext(sourcesOf(frame(), { plugin: () => plugin }).sources);
    expect(view.plugin).toBe(plugin);
    expect(new ViewContext(sourcesOf(frame()).sources).plugin).toBeNull();
  });

  it('has none of the additions, as the list of features says', () => {
    const view = new ViewContext(sourcesOf(frame()).sources);
    expect(view.has('publish')).toBe(false);
    expect(view.has('')).toBe(false);
  });

  it("writes times as SlotPilot's views do, and a lane by its driver or name in the view's language", () => {
    const shown = frame();
    shown.snapshot = {
      elapsed_ms: 0,
      track: { lanes: [{ driver: { name: 'Ada' } }, { name: 'Red' }, {}] },
    } as unknown as Snapshot;
    const t = (key: MessageKey, params?: Record<string, string | number>) =>
      translate(shown.language, key, params);
    const view = new ViewContext(sourcesOf(shown, { t }).sources);
    expect(view.format.lapTime(64_321)).toBe('1:04.321');
    expect(view.format.lapTime(null)).toBe('–');
    expect(view.format.raceClock(141_400)).toBe('02:21.4');
    expect(view.format.laneName(0)).toBe('Ada');
    expect(view.format.laneName(1)).toBe('Red');
    expect(view.format.laneName(2)).toBe(translate('en', 'lane.name', { number: 3 }));
    shown.language = 'de';
    expect(view.format.laneName(2)).toBe(translate('de', 'lane.name', { number: 3 }));
  });

  it('gives public design values as computed now, internal and unknown ones not', () => {
    const open = designValues.find((value) => value.public)!;
    const internal = designValues.find((value) => !value.public)!;
    const computed = vi.fn((property: string) => ` ${property}-value `);
    const view = new ViewContext(sourcesOf(frame(), { computed }).sources);
    expect(view.look.value(open.name)).toBe(`--${open.name}-value`);
    expect(computed).toHaveBeenCalledWith(`--${open.name}`);
    expect(view.look.value(internal.name)).toBeNull();
    expect(view.look.value('no-such-value')).toBeNull();
    expect(view.look.value(`--${open.name}`)).toBeNull();

    const unset = new ViewContext(sourcesOf(frame(), { computed: () => '  ' }).sources);
    expect(unset.look.value(open.name)).toBeNull();
  });

  it('gives its own settings as the description says', () => {
    const shown = frame();
    shown.settings = [{ type: 'text', key: 'title', label: 'Title', default: 'Club' }];
    shown.options = { title: 'Evening', other: 'x' };
    const view = new ViewContext(sourcesOf(shown).sources);
    expect(view.options).toEqual({ title: 'Evening' });
    shown.options = {};
    expect(view.options).toEqual({ title: 'Club' });
  });

  it("gives the one logo the display shows: the track's, else the theme's, else SlotPilot's", () => {
    const shown = frame();
    const view = new ViewContext(sourcesOf(shown).sources);
    expect(view.look.shownLogo).toBe('/api/track/logo');
    shown.trackLogo = null;
    expect(view.look.shownLogo).toBe('/logo-dark.svg');
    shown.scheme = 'light';
    expect(view.look.shownLogo).toBe('/logo-light.svg');
    shown.logo = '/api/extensions/club/files/logo.svg';
    expect(view.look.shownLogo).toBe('/api/extensions/club/files/logo.svg');
    shown.showLogo = false;
    expect(view.look.shownLogo).toBeNull();
    // The theme's logo stays what it is, for views of their own.
    expect(view.look.logo).toBe('/api/extensions/club/files/logo.svg');
  });

  describe('subscribe', () => {
    it('watches nothing without a listener', () => {
      const { watch, watches } = fakeWatch();
      new ViewContext(sourcesOf(frame()).sources, watch);
      expect(watches).toHaveLength(0);
    });

    it('watches everything a view reads once, for all its listeners', () => {
      const shown = frame();
      const { sources, reads } = sourcesOf(shown);
      const { watch, watches } = fakeWatch();
      const view = new ViewContext(sources, watch);
      view.subscribe(() => {});
      view.subscribe(() => {});
      expect(watches).toHaveLength(1);
      // What only built-in views get is no part of the interface.
      const commands = ['role', 'raceControl', 'error', 'lost'];
      for (const key of Object.keys(shown).filter((key) => !commands.includes(key))) {
        expect(reads, key).toContain(key);
      }
    });

    it('calls every listener on a change, until it unsubscribes', () => {
      const { watch, watches } = fakeWatch();
      const view = new ViewContext(sourcesOf(frame()).sources, watch);
      const first = vi.fn();
      const second = vi.fn();
      const stopFirst = view.subscribe(first);
      const stopSecond = view.subscribe(second);
      watches[0].changed();
      expect(first).toHaveBeenCalledOnce();
      expect(second).toHaveBeenCalledOnce();

      stopFirst();
      stopFirst();
      watches[0].changed();
      expect(first).toHaveBeenCalledOnce();
      expect(second).toHaveBeenCalledTimes(2);
      expect(watches[0].stopped).toBe(false);

      stopSecond();
      expect(watches[0].stopped).toBe(true);
    });

    it('watches again for a new listener after the last one left', () => {
      const { watch, watches } = fakeWatch();
      const view = new ViewContext(sourcesOf(frame()).sources, watch);
      view.subscribe(() => {})();
      const listener = vi.fn();
      view.subscribe(listener);
      expect(watches).toHaveLength(2);
      watches[1].changed();
      expect(listener).toHaveBeenCalledOnce();
    });

    it('goes on to the other listeners when one fails', () => {
      const error = vi.spyOn(console, 'error').mockImplementation(() => {});
      const { watch, watches } = fakeWatch();
      const view = new ViewContext(sourcesOf(frame()).sources, watch);
      const after = vi.fn();
      view.subscribe(() => {
        throw new Error('broken');
      });
      view.subscribe(after);
      watches[0].changed();
      expect(after).toHaveBeenCalledOnce();
      expect(error).toHaveBeenCalledOnce();
    });
  });

  describe('onAnnouncement', () => {
    const fastest: ViewAnnouncement = {
      event: { kind: 'fastest_lap', lane: 0, time_ms: 4_000 },
      text: 'Fastest lap',
      at_ms: 12_000,
    };
    const paused: ViewAnnouncement = { event: { kind: 'race_paused' }, text: null, at_ms: 13_000 };

    it('hands every announcement to every listener, in order, until it unsubscribes', () => {
      const view = new ViewContext(sourcesOf(frame()).sources);
      const first: ViewAnnouncement[] = [];
      const second: ViewAnnouncement[] = [];
      const stopFirst = view.onAnnouncement((each) => first.push(each));
      view.onAnnouncement((each) => second.push(each));
      view.announce([fastest, paused]);
      expect(first).toEqual([fastest, paused]);
      expect(second).toEqual([fastest, paused]);

      stopFirst();
      view.announce([fastest]);
      expect(first).toHaveLength(2);
      expect(second).toEqual([fastest, paused, fastest]);
    });

    it('goes on to the other listeners when one fails', () => {
      const error = vi.spyOn(console, 'error').mockImplementation(() => {});
      const view = new ViewContext(sourcesOf(frame()).sources);
      const after = vi.fn();
      view.onAnnouncement(() => {
        throw new Error('broken');
      });
      view.onAnnouncement(after);
      view.announce([fastest]);
      expect(after).toHaveBeenCalledWith(fastest);
      expect(error).toHaveBeenCalledOnce();
    });
  });

  it('says what the frame is logged in as, for the views and blocks built in', () => {
    const shown = frame();
    const view = new ViewContext(sourcesOf(shown).sources);
    expect(view.login).toBeNull();
    shown.role = 'race_control';
    expect(view.login).toBe('race_control');
    shown.role = 'admin';
    expect(view.login).toBe('admin');
  });

  describe('commands', () => {
    /** A race in `state`, with a chaos switch on if `chaosOn`. */
    const race = (state: Snapshot['state'], chaosOn = false) =>
      ({
        elapsed_ms: 0,
        state,
        start_lights: null,
        chaos_switches: chaosOn ? [{ lane: 0 }] : [],
        track: { lanes: [{ name: 'Inside' }] },
      }) as unknown as Snapshot;
    /** A status whose one device is `state`. */
    const devices = (state: string) =>
      ({
        devices: [
          {
            id: 'box',
            name: 'Box',
            main: true,
            on_failure: 'pause',
            state,
            clock: 'main',
            timing_inputs: true,
          },
        ],
        recovery: null,
      }) as unknown as Status;
    const buttons = (() => {}) as unknown as RaceControl;

    it("gives race control's buttons while they show, never in a preview", () => {
      const shown = frame();
      const view = new ViewContext(sourcesOf(shown).sources);
      expect(view.commands.raceControl).toBeNull();
      shown.raceControl = buttons;
      expect(view.commands.raceControl).toBe(buttons);
      shown.preview = true;
      expect(view.commands.raceControl).toBeNull();
    });

    it('calls chaos for everyone, without a login', () => {
      const shown = frame();
      shown.snapshot = race('running');
      const { sources, sent } = sourcesOf(shown);
      const view = new ViewContext(sources);
      view.commands.chaos();
      expect(sent).toEqual([{ type: 'chaos' }]);
    });

    it('calls no chaos in a preview or a replay', () => {
      const shown = frame();
      shown.snapshot = race('running');
      const { sources, sent } = sourcesOf(shown);
      const view = new ViewContext(sources);
      shown.preview = true;
      view.commands.chaos();
      shown.preview = false;
      for (const source of ['replay', 'sample'] as const) {
        shown.source = source;
        view.commands.chaos();
      }
      expect(sent).toEqual([]);
    });

    it("gives the phone pause and resume only with race control's login", () => {
      const shown = frame();
      shown.snapshot = race('running');
      const { sources, sent } = sourcesOf(shown);
      const view = new ViewContext(sources);
      expect(view.commands.buttons).toEqual({ chaos: true, toggle: null });
      view.commands.toggle();
      expect(sent).toEqual([]);

      shown.role = 'race_control';
      expect(view.commands.buttons).toEqual({ chaos: true, toggle: 'pause' });
      view.commands.toggle();
      shown.snapshot = race('paused');
      expect(view.commands.buttons).toEqual({ chaos: false, toggle: 'resume' });
      view.commands.toggle();
      expect(sent).toEqual([{ type: 'pause' }, { type: 'resume' }]);
    });

    it('gives the phone no buttons in a preview or a replay', () => {
      const shown = frame();
      shown.snapshot = race('running');
      shown.role = 'admin';
      const { sources, sent } = sourcesOf(shown);
      const view = new ViewContext(sources);
      shown.source = 'replay';
      expect(view.commands.buttons).toEqual({ chaos: false, toggle: null });
      shown.source = 'live';
      shown.preview = true;
      expect(view.commands.buttons).toEqual({ chaos: false, toggle: null });
      view.commands.toggle();
      expect(sent).toEqual([]);
    });

    it('holds a resume back as race control does, and sends none then', () => {
      const shown = frame();
      shown.snapshot = race('paused');
      shown.role = 'race_control';
      shown.status = devices('failed');
      const { sources, sent } = sourcesOf(shown);
      const view = new ViewContext(sources);
      expect(view.commands.toggleHeld).toBe(translate('en', 'race.devices.blocking'));
      view.commands.toggle();
      expect(sent).toEqual([]);

      shown.status = devices('connected');
      expect(view.commands.toggleHeld).toBeNull();
      view.commands.toggle();
      expect(sent).toEqual([{ type: 'resume' }]);
    });

    it('says why the service refused, whether a run waits to be recovered and the connection is lost', () => {
      const shown = frame();
      const view = new ViewContext(sourcesOf(shown).sources);
      expect(view.commands).toMatchObject({ error: null, recovery: false, lost: false });
      shown.error = 'not_allowed' as ErrorCode;
      shown.status = { devices: [] as DeviceStatus[], recovery: { at_ms: 0 } } as unknown as Status;
      shown.lost = true;
      expect(view.commands).toMatchObject({ error: 'not_allowed', recovery: true, lost: true });
    });
  });
});

describe('blockCommands', () => {
  /** A race in `state`. */
  const race = (state: Snapshot['state']) =>
    ({
      elapsed_ms: 0,
      state,
      start_lights: null,
      chaos_switches: [],
      track: { lanes: [{ name: 'Inside' }] },
    }) as unknown as Snapshot;
  const buttons = (() => {}) as unknown as RaceControl;

  /** A view logged in as race control during a run, with race control's
   * buttons given, and the commands of a block in it. */
  function setup(
    gives: 'none' | 'chaos' | 'race_control',
    controls: 'overlay' | 'phone' | 'footer' | 'chaos' | 'block' = 'block',
  ) {
    const shown = frame();
    shown.snapshot = race('running');
    shown.role = 'race_control';
    shown.raceControl = buttons;
    shown.error = 'not_allowed' as ErrorCode;
    const { sources, sent } = sourcesOf(shown);
    const view = new ViewContext(sources);
    let layout: 'overlay' | 'phone' | 'footer' | 'chaos' | 'block' = controls;
    const commands = blockCommands(
      view.commands,
      () => gives,
      () => layout,
    );
    return { shown, sent, commands, controls: (next: typeof layout) => (layout = next) };
  }

  it('gives a block of no commands none, whatever the login', () => {
    const { commands, sent } = setup('none');
    expect(commands.raceControl).toBeNull();
    expect(commands.buttons).toEqual({ chaos: false, toggle: null });
    expect(commands.toggleHeld).toBeNull();
    expect(commands.error).toBeNull();
    commands.chaos();
    commands.toggle();
    expect(sent).toEqual([]);
  });

  it('gives the chaos button chaos only, and race control in its place on a chaos layout', () => {
    const { commands, sent, controls } = setup('chaos', 'chaos');
    expect(commands.buttons).toEqual({ chaos: true, toggle: null });
    expect(commands.raceControl).toBe(buttons);
    commands.chaos();
    commands.toggle();
    expect(sent).toEqual([{ type: 'chaos' }]);
    expect(commands.error).toBe('not_allowed');
    // Where race control has a block of its own, the button stays.
    controls('block');
    expect(commands.raceControl).toBeNull();
    controls('overlay');
    expect(commands.raceControl).toBeNull();
  });

  it("gives race control's blocks all, their buttons only where the layout has them in a block", () => {
    const { commands, sent, controls } = setup('race_control');
    expect(commands.raceControl).toBe(buttons);
    expect(commands.buttons).toEqual({ chaos: true, toggle: 'pause' });
    commands.toggle();
    commands.chaos();
    expect(sent).toEqual([{ type: 'pause' }, { type: 'chaos' }]);
    // Over the layout, or beside the phone's own, they are the frame's.
    for (const other of ['overlay', 'phone', 'chaos'] as const) {
      controls(other);
      expect(commands.raceControl, other).toBeNull();
    }
  });

  it('leaves the rights to the login: without one, no pause and no buttons of race control', () => {
    const { shown, commands, sent } = setup('race_control');
    shown.role = null;
    shown.raceControl = null;
    expect(commands.buttons).toEqual({ chaos: true, toggle: null });
    expect(commands.raceControl).toBeNull();
    commands.toggle();
    expect(sent).toEqual([]);
  });

  it('calls no chaos in a preview, whatever the block', () => {
    const { shown, commands, sent } = setup('chaos', 'chaos');
    shown.preview = true;
    commands.chaos();
    expect(commands.raceControl).toBeNull();
    expect(sent).toEqual([]);
  });
});
