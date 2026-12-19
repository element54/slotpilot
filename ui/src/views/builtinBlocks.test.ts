import { describe, expect, it } from 'vitest';
import { translate, type MessageKey } from '../lib/i18n';
import type { Snapshot } from '../lib/protocol';
import { blockEntries, blockEntry } from '../lib/views/blockEntries';
import { BlockContext } from '../lib/views/blockContext.svelte';
import type { LogEntry } from '../lib/views/events';
import type { GhostSetup } from '../lib/views/ghost';
import type { ViewAnnouncement } from '../lib/views/viewApi';
import { ViewContext, type ViewSources } from '../lib/views/viewContext.svelte';
import { builtinBlock, builtinBlocks } from './builtinBlocks';
import type { SvelteMounting } from './mounting';
import { allCardParts } from '../lib/blocks/laneCards';
import BestLapsBlock from './blocks/BestLapsBlock.svelte';
import BestNoticeBlock from './blocks/BestNoticeBlock.svelte';
import BracketBlock from './blocks/BracketBlock.svelte';
import ClockBlock from './blocks/ClockBlock.svelte';
import EveningBlock from './blocks/EveningBlock.svelte';
import FuelBlock from './blocks/FuelBlock.svelte';
import GhostBlock from './blocks/GhostBlock.svelte';
import HeatPlanBlock from './blocks/HeatPlanBlock.svelte';
import LapChartBlock from './blocks/LapChartBlock.svelte';
import LastLapsBlock from './blocks/LastLapsBlock.svelte';
import SectorsBlock from './blocks/SectorsBlock.svelte';
import SeriesBlock from './blocks/SeriesBlock.svelte';
import TiresBlock from './blocks/TiresBlock.svelte';
import LaneCards from './blocks/LaneCards.svelte';
import LapsBlock from './blocks/LapsBlock.svelte';
import LogoBlock from './blocks/LogoBlock.svelte';
import StandingsBlock from './blocks/StandingsBlock.svelte';
import StartLightsBlock from './blocks/StartLightsBlock.svelte';
import StatusBlock from './blocks/StatusBlock.svelte';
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
    ghost: null as GhostSetup | null,
  };
}

/** A block's interface in a layout over `shown`, as the frame makes it;
 * `view` gets the view's context. */
function blockOf(
  shown: ReturnType<typeof frame>,
  type = 'lane-cards',
  options: () => Readonly<Record<string, unknown>> = () => ({}),
  view: (context: ViewContext) => void = () => {},
) {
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
    ghost: () => shown.ghost,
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
  const context = new ViewContext(sources);
  view(context);
  return new BlockContext(context, {
    area: () => ({ width: 640, height: 360 }),
    unit: () => 0.4,
    settings: () => blockEntry(type)?.settings ?? [],
    options,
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
      ['lanes', 'parts', 'snapshot', 'speed', 't'],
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
    expect(cards.parts).toEqual(allCardParts);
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

describe('the blocks of the race', () => {
  it('gives each its props over the interface', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const types = ['clock', 'laps', 'standings', 'start-lights', 'status', 'logo'];
    for (const type of types) modules.get(type)!.mount(target, blockOf(frame(), type));
    expect(mounted.map((each) => each.component)).toEqual([
      ClockBlock,
      LapsBlock,
      StandingsBlock,
      StartLightsBlock,
      StatusBlock,
      LogoBlock,
    ]);
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      ['options', 'snapshot', 't'],
      ['options', 'snapshot', 't'],
      ['lanes', 'options', 'snapshot', 't'],
      ['lanes', 'options', 'snapshot', 't'],
      ['snapshot', 't'],
      ['options', 'snapshot', 'trackLogo'],
    ]);
  });

  it("hands on the block's own settings, as the layout gives them", () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const given = { caption: false, progress: 'yes' };
    const shown = frame();
    modules.get('clock')!.mount(
      target,
      blockOf(shown, 'clock', () => given),
    );
    modules.get('lane-cards')!.mount(
      target,
      blockOf(shown, 'lane-cards', () => ({ tiles: false })),
    );
    modules.get('standings')!.mount(target, blockOf(shown, 'standings'));
    const [clock, cards, standings] = mounted.map((each) => each.props);
    // Valid values count, others give the default; the rest is the default.
    expect(clock.options).toEqual({ caption: false, progress: true });
    expect(cards.parts).toEqual({ pictures: true, tiles: false, gauges: true });
    expect(standings.options).toEqual({ laps: true, last: true, best: true, gap: true });
    expect(standings.lanes).toBe(shown.lanes);
  });
});

describe('the blocks of times and of the kinds of race', () => {
  it('gives each its props over the interface', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const types = [
      'last-laps',
      'best-laps',
      'lap-chart',
      'sectors',
      'ghost',
      'best-notice',
      'fuel',
      'tires',
      'heat-plan',
      'bracket',
      'evening',
      'series',
    ];
    for (const type of types) modules.get(type)!.mount(target, blockOf(frame(), type));
    expect(mounted.map((each) => each.component)).toEqual([
      LastLapsBlock,
      BestLapsBlock,
      LapChartBlock,
      SectorsBlock,
      GhostBlock,
      BestNoticeBlock,
      FuelBlock,
      TiresBlock,
      HeatPlanBlock,
      BracketBlock,
      EveningBlock,
      SeriesBlock,
    ]);
    const listed = ['lanes', 'options', 'snapshot', 't'];
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      ['area', 'lanes', 'options', 'snapshot', 't', 'unit'],
      listed,
      listed,
      listed,
      ['ghost', 'lanes', 'snapshot', 't'],
      ['heard', 'options', 'snapshot', 't'],
      listed,
      listed,
      ['options', 'snapshot', 't'],
      ['snapshot', 't'],
      ['options', 'snapshot', 't'],
      ['lanes', 'load', 'options', 'snapshot', 't'],
    ]);
  });

  it('hands the last laps the area of their field and its unit', () => {
    const { svelte, mounted } = fakeSvelte();
    builtinBlocks(svelte).get('last-laps')!.mount(target, blockOf(frame(), 'last-laps'));
    const [laps] = mounted.map((each) => each.props);
    expect(laps.area).toEqual({ width: 640, height: 360 });
    expect(laps.unit).toBe(0.4);
  });

  it("hands the ghost the display's setup and the lanes shown", () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    builtinBlocks(svelte).get('ghost')!.mount(target, blockOf(shown, 'ghost'));
    const [ghost] = mounted.map((each) => each.props);
    expect(ghost.ghost).toBeNull();
    shown.ghost = { source: 'run', laps: null };
    expect(ghost.ghost).toBe(shown.ghost);
    expect(ghost.lanes).toBe(shown.lanes);
  });

  it('hands the best lap notice the race events the view hears', () => {
    const { svelte, mounted } = fakeSvelte();
    let view: ViewContext | null = null;
    const block = blockOf(frame(), 'best-notice', undefined, (context) => (view = context));
    builtinBlocks(svelte).get('best-notice')!.mount(target, block);
    const [notice] = mounted.map((each) => each.props);
    const heard: ViewAnnouncement[] = [];
    const heardBy = notice.heard as (listener: (a: ViewAnnouncement) => void) => () => void;
    const stop = heardBy((announcement) => heard.push(announcement));
    const fastest = {
      event: { kind: 'fastest_lap', lane: 0, time_ms: 4_800 },
      text: 'Fastest lap',
      at_ms: 1_000,
    } as ViewAnnouncement;
    view!.announce([fastest]);
    stop();
    view!.announce([fastest]);
    expect(heard).toEqual([fastest]);
    expect(notice.options).toEqual({ personal: false, fastest: true });
  });

  it('reads a series for the block series as it is given', async () => {
    const { svelte, mounted } = fakeSvelte();
    const read: number[] = [];
    const reader = (id: number) => {
      read.push(id);
      return Promise.reject(new Error('none'));
    };
    builtinBlocks(svelte, reader).get('series')!.mount(target, blockOf(frame(), 'series'));
    const [series] = mounted.map((each) => each.props);
    const load = series.load as (id: number) => Promise<unknown>;
    await expect(load(4)).rejects.toThrow('none');
    expect(read).toEqual([4]);
  });
});
