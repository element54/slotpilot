import { afterEach, describe, expect, it, vi } from 'vitest';
import { designValues, extensionApi } from '../designValues';
import type { FormDescription } from '../form/described';
import { translate, type MessageKey } from '../i18n';
import type { Snapshot, Status } from '../protocol';
import { VIEW_API, type ViewAnnouncement, type ViewLogEntry } from './viewApi';
import { ViewContext, viewOptions, type ViewSources, type Watch } from './viewContext.svelte';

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
    speed: 'scale' as 'off' | 'real' | 'scale',
    settings: [] as FormDescription,
    options: {} as Record<string, string>,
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
    speed: read('speed'),
    ghost: () => null,
    settings: read('settings'),
    options: read('options'),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
    ...more,
  };
  return { sources, reads, chosen };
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
      for (const key of Object.keys(shown)) expect(reads, key).toContain(key);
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
});

describe('viewOptions', () => {
  const description: FormDescription = [
    { type: 'text', key: 'title', label: 'Title', default: 'Club', max_length: 8 },
    { type: 'number', key: 'laps', label: 'Laps', default: 5, min: 1, max: 20, step: 1 },
    {
      type: 'group',
      key: 'look',
      label: 'Look',
      fields: [
        {
          type: 'choice',
          key: 'size',
          label: 'Size',
          default: 'big',
          options: [
            { value: 'big', label: 'Big' },
            { value: 'small', label: 'Small' },
          ],
        },
        { type: 'color', key: 'tint', label: 'Tint', default: '#ff0000' },
      ],
    },
  ];

  it('gives the defaults where nothing is given', () => {
    expect(viewOptions(description, {})).toEqual({
      title: 'Club',
      laps: 5,
      size: 'big',
      tint: '#ff0000',
    });
    expect(viewOptions([], {})).toEqual({});
  });

  it('takes valid values, a number as a number', () => {
    expect(
      viewOptions(description, { title: 'Final', laps: '12', size: 'small', tint: '#00ff00' }),
    ).toEqual({ title: 'Final', laps: 12, size: 'small', tint: '#00ff00' });
  });

  it('gives the default for an invalid value', () => {
    expect(
      viewOptions(description, { title: 'Far too long', laps: '30', size: 'huge', tint: 'red' }),
    ).toEqual({ title: 'Club', laps: 5, size: 'big', tint: '#ff0000' });
    expect(viewOptions(description, { laps: 'many' }).laps).toBe(5);
    expect(viewOptions(description, { laps: '2.5' }).laps).toBe(5);
    expect(viewOptions(description, { laps: '' }).laps).toBe(5);
  });

  it('leaves out what the description does not name', () => {
    expect(viewOptions(description, { other: 'x' })).not.toHaveProperty('other');
    expect(Object.keys(viewOptions(description, { other: 'x' }))).toEqual([
      'title',
      'laps',
      'size',
      'tint',
    ]);
  });
});
