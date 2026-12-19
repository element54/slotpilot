import { describe, expect, it } from 'vitest';
import { translate, type MessageKey } from '../lib/i18n';
import type { Snapshot } from '../lib/protocol';
import { blockEntries } from '../lib/views/blockEntries';
import { BlockContext } from '../lib/views/blockContext.svelte';
import type { LogEntry } from '../lib/views/events';
import { ViewContext, type ViewSources } from '../lib/views/viewContext.svelte';
import { builtinBlock, builtinBlocks } from './builtinBlocks';
import type { SvelteMounting } from './builtinViews';
import LaneCards from './blocks/LaneCards.svelte';
import TvFooter from './blocks/TvFooter.svelte';
import TvHeader from './blocks/TvHeader.svelte';

/** A snapshot told apart by its clock; it is handed on as it is. */
const snapshot = (elapsed_ms: number) => ({ elapsed_ms }) as unknown as Snapshot;

/** What the frame holds, changeable by the test. */
function frame() {
  return {
    snapshot: snapshot(0),
    lanes: [0, 1] as readonly number[],
    log: [] as LogEntry[],
    language: 'en' as 'de' | 'en',
    trackLogo: '/api/track/logo' as string | null,
    speed: 'scale' as 'off' | 'real' | 'scale',
  };
}

/** A block's interface in a layout over `shown`, as the frame makes it. */
function blockOf(shown: ReturnType<typeof frame>) {
  const sources: ViewSources = {
    id: () => 'own-layout',
    snapshot: () => shown.snapshot,
    status: () => null,
    source: () => 'live',
    preview: () => false,
    connected: () => true,
    area: () => ({ width: 1280, height: 720 }),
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
    ghost: () => null,
    settings: () => [],
    options: () => ({}),
    t: (key: MessageKey) => translate(shown.language, key),
    computed: () => '',
    commands: {
      role: () => null,
      raceControl: () => null,
      error: () => null,
      lost: () => false,
      send: () => {},
    },
  };
  return new BlockContext(new ViewContext(sources), {
    area: () => ({ width: 640, height: 360 }),
    unit: () => 0.4,
    settings: () => [],
    options: () => ({}),
  });
}

/** Svelte's mount and unmount as far as the adapter calls them. */
function fakeSvelte() {
  const mounted: { component: unknown; props: Record<string, unknown> }[] = [];
  const svelte = {
    mount: (component: unknown, options: { props: Record<string, unknown> }) => {
      mounted.push({ component, props: options.props });
      return {};
    },
    unmount: () => Promise.resolve(),
  } as unknown as SvelteMounting;
  return { svelte, mounted };
}

const target = {} as HTMLElement;

describe('the blocks built in', () => {
  it('has a module for every block built in, and one only for those', () => {
    const modules = builtinBlocks(fakeSvelte().svelte);
    const builtin = blockEntries()
      .filter((entry) => entry.kind === 'builtin')
      .map((entry) => entry.type);
    expect([...modules.keys()].sort()).toEqual([...builtin].sort());
    for (const type of builtin) expect(builtinBlock(type), type).not.toBeNull();
    expect(builtinBlock('no-such-block')).toBeNull();
    expect(builtinBlock('club.wind')).toBeNull();
  });

  it('gives the parts of the TV big screen the props they read as its children', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const block = blockOf(frame());
    for (const type of ['header', 'lane-cards', 'footer']) modules.get(type)!.mount(target, block);
    expect(mounted.map((each) => each.component)).toEqual([TvHeader, LaneCards, TvFooter]);
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      ['snapshot', 't', 'trackLogo'],
      ['lanes', 'snapshot', 'speed', 't'],
      ['log', 'snapshot', 't'],
    ]);
  });

  it("hands on what the view's interface reads now, without copies", () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const shown = frame();
    const block = blockOf(shown);
    for (const type of ['header', 'lane-cards', 'footer']) modules.get(type)!.mount(target, block);
    const [header, cards, footer] = mounted.map((each) => each.props);
    expect(header.snapshot).toBe(shown.snapshot);
    expect(header.trackLogo).toBe('/api/track/logo');
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('scale');
    expect(footer.log).toBe(shown.log);

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.log = [{ id: 0, at_ms: 4_000, text: 'Fastest lap' }];
    shown.trackLogo = null;
    shown.speed = 'off';
    shown.language = 'de';

    expect(cards.snapshot).toBe(shown.snapshot);
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('off');
    expect(header.trackLogo).toBeNull();
    expect(footer.log).toBe(shown.log);
    const t = footer.t as (key: MessageKey) => string;
    expect(t('view.fastest_lap')).toBe(translate('de', 'view.fastest_lap'));
  });
});
