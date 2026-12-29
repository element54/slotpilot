import { describe, expect, it } from 'vitest';
import { translate, type MessageKey } from '../lib/i18n';
import type { Snapshot, Status } from '../lib/protocol';
import { blockEntries, blockEntry } from '../lib/views/blockEntries';
import { BlockContext } from '../lib/views/blockContext.svelte';
import type { LogEntry } from '../lib/views/events';
import type { GhostSetup } from '../lib/views/ghost';
import type { ViewAnnouncement, ViewReplay } from '../lib/views/viewApi';
import { ViewContext, type ViewSources } from '../lib/views/viewContext.svelte';
import { builtinBlock, builtinBlocks } from './builtinBlocks';
import type { SvelteMounting } from './mounting';
import { allCardParts } from '../lib/blocks/laneCards';
import BestLapsBlock from './blocks/BestLapsBlock.svelte';
import BestNoticeBlock from './blocks/BestNoticeBlock.svelte';
import BoardsFooter from './blocks/BoardsFooter.svelte';
import BoardsHeader from './blocks/BoardsHeader.svelte';
import BracketBlock from './blocks/BracketBlock.svelte';
import ChronoHeader from './blocks/ChronoHeader.svelte';
import ChronoWatches from './blocks/ChronoWatches.svelte';
import ClockBlock from './blocks/ClockBlock.svelte';
import CockpitCards from './blocks/CockpitCards.svelte';
import CockpitColumns from './blocks/CockpitColumns.svelte';
import EveningBlock from './blocks/EveningBlock.svelte';
import FuelBlock from './blocks/FuelBlock.svelte';
import GhostBlock from './blocks/GhostBlock.svelte';
import HeatPlanBlock from './blocks/HeatPlanBlock.svelte';
import ImageBlock from './blocks/ImageBlock.svelte';
import LapChartBlock from './blocks/LapChartBlock.svelte';
import LastLapsBlock from './blocks/LastLapsBlock.svelte';
import SectorsBlock from './blocks/SectorsBlock.svelte';
import SeriesBlock from './blocks/SeriesBlock.svelte';
import SignupQrBlock from './blocks/SignupQrBlock.svelte';
import SportDials from './blocks/SportDials.svelte';
import SportHeader from './blocks/SportHeader.svelte';
import TextBlock from './blocks/TextBlock.svelte';
import TickerBlock from './blocks/TickerBlock.svelte';
import TimeOfDayBlock from './blocks/TimeOfDayBlock.svelte';
import TiresBlock from './blocks/TiresBlock.svelte';
import LaneBoards from './blocks/LaneBoards.svelte';
import LaneCards from './blocks/LaneCards.svelte';
import LapsBlock from './blocks/LapsBlock.svelte';
import LogoBlock from './blocks/LogoBlock.svelte';
import StandingsBlock from './blocks/StandingsBlock.svelte';
import StartLightsBlock from './blocks/StartLightsBlock.svelte';
import StatusBlock from './blocks/StatusBlock.svelte';
import TowerList from './blocks/TowerList.svelte';
import TowerSide from './blocks/TowerSide.svelte';
import TrackPower from './blocks/TrackPower.svelte';
import TvFooter from './blocks/TvFooter.svelte';
import TvHeader from './blocks/TvHeader.svelte';
import VintageBoard from './blocks/VintageBoard.svelte';
import VintageClock from './blocks/VintageClock.svelte';
import RaceControlBlock from './blocks/RaceControlBlock.svelte';
import ChaosView from './ChaosView.svelte';
import PhoneView from './PhoneView.svelte';
import type { ClientMessage } from '../lib/protocol';
import type { RaceControl } from '../lib/views/viewContext.svelte';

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
    showLogo: true,
    speed: 'scale' as 'off' | 'real' | 'scale',
    ghost: null as GhostSetup | null,
    image: null as string | null,
    status: null as Status | null,
    preview: false,
    replay: null as ViewReplay | null,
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
    status: () => shown.status,
    source: () => 'live',
    replay: () => shown.replay,
    preview: () => shown.preview,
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
    showLogo: () => shown.showLogo,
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
    image: () => shown.image,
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
      ['options', 'replay', 'showLogo', 'snapshot', 't', 'trackLogo'],
      ['lanes', 'parts', 'snapshot', 'speed', 't'],
      ['log', 'options', 'snapshot', 't'],
    ]);
  });

  it('tells every block with the race clock how the replay plays', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const shown = frame();
    const types = ['header', 'tower-side', 'sport-header', 'vintage-clock', 'boards-footer'];
    for (const type of [...types, 'clock', 'text', 'phone']) {
      modules.get(type)!.mount(target, blockOf(shown, type));
    }
    expect(mounted.map(({ props }) => props.replay)).toEqual(Array(8).fill(null));
    const replay = { paused: false, speed: 4 };
    shown.replay = replay;
    for (const { props } of mounted) expect(props.replay).toBe(replay);
  });

  it("hands on what the view's interface reads now, without copies", () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const shown = frame();
    for (const type of ['header', 'lane-cards', 'footer']) {
      modules.get(type)!.mount(target, blockOf(shown, type));
    }
    const [header, cards, footer] = mounted.map((each) => each.props);
    expect(header.snapshot).toBe(shown.snapshot);
    expect(header.trackLogo).toBe('/api/track/logo');
    expect(header.showLogo).toBe(true);
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('scale');
    expect(cards.parts).toEqual(allCardParts);
    expect(footer.log).toBe(shown.log);
    // Without settings, as the TV's layout gives them, every part shows.
    expect(header.options).toEqual({
      logos: true,
      session: true,
      weather: true,
      state: true,
      clock: true,
    });
    expect(footer.options).toEqual({ fastest: true, event: true, track: true });

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.log = [{ id: 0, at_ms: 4_000, text: 'Fastest lap' }];
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.speed = 'off';
    shown.language = 'de';

    expect(cards.snapshot).toBe(shown.snapshot);
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('off');
    expect(header.trackLogo).toBeNull();
    expect(header.showLogo).toBe(false);
    expect(footer.log).toBe(shown.log);
    const t = footer.t as (key: MessageKey) => string;
    expect(t('view.fastest_lap')).toBe(translate('de', 'view.fastest_lap'));
  });
});

describe('the parts of the timing tower', () => {
  it('gives them the props they read as its children, the board the area of its field', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const shown = frame();
    for (const type of ['tower-list', 'tower-side']) {
      modules.get(type)!.mount(target, blockOf(shown, type));
    }
    expect(mounted.map((each) => each.component)).toEqual([TowerList, TowerSide]);
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      ['area', 'lanes', 'showLogo', 'snapshot', 'speed', 't', 'trackLogo'],
      ['log', 'replay', 'snapshot', 't'],
    ]);
    const [board, column] = mounted.map((each) => each.props);
    expect(board.snapshot).toBe(shown.snapshot);
    expect(board.lanes).toBe(shown.lanes);
    expect(board.speed).toBe('scale');
    expect(board.trackLogo).toBe('/api/track/logo');
    expect(board.showLogo).toBe(true);
    expect(board.area).toEqual({ width: 640, height: 360 });
    expect(column.log).toBe(shown.log);

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.log = [{ id: 0, at_ms: 4_000, text: 'Fastest lap' }];
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.speed = 'off';
    shown.language = 'de';

    expect(board.snapshot).toBe(shown.snapshot);
    expect(board.lanes).toBe(shown.lanes);
    expect(board.speed).toBe('off');
    expect(board.trackLogo).toBeNull();
    expect(board.showLogo).toBe(false);
    expect(column.snapshot).toBe(shown.snapshot);
    expect(column.log).toBe(shown.log);
    const t = column.t as (key: MessageKey) => string;
    expect(t('view.fastest_lap')).toBe(translate('de', 'view.fastest_lap'));
  });
});

describe('the cards of the driver cockpit', () => {
  it('gives them the props they read as its children, the ghost of the display too', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    builtinBlocks(svelte).get('cockpit-cards')!.mount(target, blockOf(shown, 'cockpit-cards'));
    const [{ component, props: cards }] = mounted;
    expect(component).toBe(CockpitCards);
    expect(Object.keys(cards).sort()).toEqual(['ghost', 'lanes', 'snapshot', 'speed', 't']);
    expect(cards.snapshot).toBe(shown.snapshot);
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('scale');
    expect(cards.ghost).toBeNull();

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.ghost = { source: 'run', laps: null };
    shown.language = 'de';

    expect(cards.snapshot).toBe(shown.snapshot);
    expect(cards.lanes).toBe(shown.lanes);
    expect(cards.speed).toBe('off');
    expect(cards.ghost).toBe(shown.ghost);
    const t = cards.t as (key: MessageKey) => string;
    expect(t('view.last_lap')).toBe(translate('de', 'view.last_lap'));
  });
});

describe('the parts of the cockpit in columns', () => {
  it('gives them the props they read as its children, the ghost of the display to the columns', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const blocks = builtinBlocks(svelte);
    blocks.get('cockpit-columns')!.mount(target, blockOf(shown, 'cockpit-columns'));
    blocks.get('track-power')!.mount(target, blockOf(shown, 'track-power'));
    const [{ component: first, props: columns }, { component: second, props: bar }] = mounted;
    expect(first).toBe(CockpitColumns);
    expect(second).toBe(TrackPower);
    expect(Object.keys(columns).sort()).toEqual(['ghost', 'lanes', 'snapshot', 'speed', 't']);
    expect(Object.keys(bar).sort()).toEqual(['snapshot', 't']);
    expect(columns.snapshot).toBe(shown.snapshot);
    expect(columns.lanes).toBe(shown.lanes);
    expect(columns.speed).toBe('scale');
    expect(columns.ghost).toBeNull();
    expect(bar.snapshot).toBe(shown.snapshot);

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.ghost = { source: 'run', laps: null };
    shown.language = 'de';

    expect(columns.snapshot).toBe(shown.snapshot);
    expect(columns.lanes).toBe(shown.lanes);
    expect(columns.speed).toBe('off');
    expect(columns.ghost).toBe(shown.ghost);
    expect(bar.snapshot).toBe(shown.snapshot);
    const t = bar.t as (key: MessageKey) => string;
    expect(t('power.on')).toBe(translate('de', 'power.on'));
    const columnsT = columns.t as (key: MessageKey) => string;
    expect(columnsT('view.last_lap')).toBe(translate('de', 'view.last_lap'));
  });
});

describe('the parts of the sports gauges', () => {
  it('gives them the props they read as its children, the track logo to the head', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const blocks = builtinBlocks(svelte);
    blocks.get('sport-header')!.mount(target, blockOf(shown, 'sport-header'));
    blocks.get('sport-dials')!.mount(target, blockOf(shown, 'sport-dials'));
    const [{ component: first, props: head }, { component: second, props: dials }] = mounted;
    expect(first).toBe(SportHeader);
    expect(second).toBe(SportDials);
    expect(Object.keys(head).sort()).toEqual(['replay', 'showLogo', 'snapshot', 't', 'trackLogo']);
    expect(Object.keys(dials).sort()).toEqual(['lanes', 'snapshot', 'speed', 't']);
    expect(head.snapshot).toBe(shown.snapshot);
    expect(head.trackLogo).toBe('/api/track/logo');
    expect(head.showLogo).toBe(true);
    expect(dials.snapshot).toBe(shown.snapshot);
    expect(dials.lanes).toBe(shown.lanes);
    expect(dials.speed).toBe('scale');

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.language = 'de';

    expect(head.snapshot).toBe(shown.snapshot);
    expect(head.trackLogo).toBeNull();
    expect(head.showLogo).toBe(false);
    expect(dials.snapshot).toBe(shown.snapshot);
    expect(dials.lanes).toBe(shown.lanes);
    expect(dials.speed).toBe('off');
    const t = head.t as (key: MessageKey) => string;
    expect(t('sport.lap')).toBe(translate('de', 'sport.lap'));
    const dialsT = dials.t as (key: MessageKey) => string;
    expect(dialsT('sport.fuel')).toBe(translate('de', 'sport.fuel'));
  });
});

describe('the parts of the chronograph', () => {
  it('gives them the props they read as its children, the track logo to the head', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const blocks = builtinBlocks(svelte);
    blocks.get('chrono-header')!.mount(target, blockOf(shown, 'chrono-header'));
    blocks.get('chrono-watches')!.mount(target, blockOf(shown, 'chrono-watches'));
    const [{ component: first, props: head }, { component: second, props: watches }] = mounted;
    expect(first).toBe(ChronoHeader);
    expect(second).toBe(ChronoWatches);
    expect(Object.keys(head).sort()).toEqual(['showLogo', 'snapshot', 't', 'trackLogo']);
    expect(Object.keys(watches).sort()).toEqual(['lanes', 'snapshot', 'speed', 't']);
    expect(head.snapshot).toBe(shown.snapshot);
    expect(head.trackLogo).toBe('/api/track/logo');
    expect(head.showLogo).toBe(true);
    expect(watches.snapshot).toBe(shown.snapshot);
    expect(watches.lanes).toBe(shown.lanes);
    expect(watches.speed).toBe('scale');

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.language = 'de';

    expect(head.snapshot).toBe(shown.snapshot);
    expect(head.trackLogo).toBeNull();
    expect(head.showLogo).toBe(false);
    expect(watches.snapshot).toBe(shown.snapshot);
    expect(watches.lanes).toBe(shown.lanes);
    expect(watches.speed).toBe('off');
    const t = head.t as (key: MessageKey) => string;
    expect(t('chrono.lap')).toBe(translate('de', 'chrono.lap'));
    const watchesT = watches.t as (key: MessageKey) => string;
    expect(watchesT('chrono.fuel')).toBe(translate('de', 'chrono.fuel'));
  });
});

describe('the parts of the lane boards', () => {
  it('gives them the props they read, the logo to the head, the ghost to the boards, the events to the foot', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const blocks = builtinBlocks(svelte);
    for (const type of ['boards-header', 'lane-boards', 'boards-footer']) {
      blocks.get(type)!.mount(target, blockOf(shown, type));
    }
    expect(mounted.map(({ component }) => component)).toEqual([
      BoardsHeader,
      LaneBoards,
      BoardsFooter,
    ]);
    const [head, boards, foot] = mounted.map(({ props }) => props);
    expect(Object.keys(head).sort()).toEqual(['showLogo', 'snapshot', 't', 'trackLogo']);
    expect(Object.keys(boards).sort()).toEqual(['ghost', 'lanes', 'snapshot', 'speed', 't']);
    expect(Object.keys(foot).sort()).toEqual(['log', 'replay', 'snapshot', 't']);
    expect(head.trackLogo).toBe('/api/track/logo');
    expect(boards.ghost).toBeNull();

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.showLogo = false;
    shown.ghost = { source: 'run' } as GhostSetup;
    shown.log = [{ id: 1, at_ms: 4_000, text: 'Fastest lap' }];
    shown.language = 'de';

    for (const props of [head, boards, foot]) expect(props.snapshot).toBe(shown.snapshot);
    expect(head.showLogo).toBe(false);
    expect(boards.lanes).toBe(shown.lanes);
    expect(boards.speed).toBe('off');
    expect(boards.ghost).toBe(shown.ghost);
    expect(foot.log).toBe(shown.log);
    const t = boards.t as (key: MessageKey) => string;
    expect(t('boards.laps')).toBe(translate('de', 'boards.laps'));
  });
});

describe('the parts of the vintage board', () => {
  it('gives them the props they read as its children, the track logo to the board', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const blocks = builtinBlocks(svelte);
    blocks.get('vintage-board')!.mount(target, blockOf(shown, 'vintage-board'));
    blocks.get('vintage-clock')!.mount(target, blockOf(shown, 'vintage-clock'));
    const [{ component: first, props: board }, { component: second, props: clock }] = mounted;
    expect(first).toBe(VintageBoard);
    expect(second).toBe(VintageClock);
    expect(Object.keys(board).sort()).toEqual([
      'lanes',
      'showLogo',
      'snapshot',
      'speed',
      't',
      'trackLogo',
    ]);
    expect(Object.keys(clock).sort()).toEqual(['replay', 'snapshot', 't']);
    expect(board.snapshot).toBe(shown.snapshot);
    expect(board.lanes).toBe(shown.lanes);
    expect(board.speed).toBe('scale');
    expect(board.trackLogo).toBe('/api/track/logo');
    expect(board.showLogo).toBe(true);
    expect(clock.snapshot).toBe(shown.snapshot);

    shown.snapshot = snapshot(4_000);
    shown.lanes = [2];
    shown.speed = 'off';
    shown.trackLogo = null;
    shown.showLogo = false;
    shown.language = 'de';

    expect(board.snapshot).toBe(shown.snapshot);
    expect(board.lanes).toBe(shown.lanes);
    expect(board.speed).toBe('off');
    expect(board.trackLogo).toBeNull();
    expect(board.showLogo).toBe(false);
    expect(clock.snapshot).toBe(shown.snapshot);
    const t = board.t as (key: MessageKey) => string;
    expect(t('vintage.place')).toBe(translate('de', 'vintage.place'));
    const clockT = clock.t as (key: MessageKey) => string;
    expect(clockT('vintage.race_clock')).toBe(translate('de', 'vintage.race_clock'));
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
      ['options', 'replay', 'snapshot', 't'],
      ['options', 'snapshot', 't'],
      ['area', 'lanes', 'options', 'snapshot', 't', 'unit'],
      ['lanes', 'options', 'snapshot', 't'],
      ['snapshot', 't'],
      ['image', 'options', 'showLogo', 'snapshot', 'trackLogo'],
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
    expect(clock.options).toEqual({ caption: false, progress: true, weather: true });
    expect(cards.parts).toEqual({ pictures: true, tiles: false, gauges: true });
    // Worked out once for the settings, not at each card's read.
    expect(cards.parts).toBe(cards.parts);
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
    const measured = ['area', 'lanes', 'options', 'snapshot', 't', 'unit'];
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      measured,
      measured,
      listed,
      listed,
      ['ghost', 'lanes', 'snapshot', 't'],
      ['heard', 'options', 'snapshot', 't'],
      measured,
      measured,
      ['options', 'snapshot', 't'],
      ['snapshot', 't'],
      ['options', 'snapshot', 't'],
      ['lanes', 'load', 'options', 'snapshot', 't'],
    ]);
  });

  it('hands the lists that choose their columns the area of their field and its unit', () => {
    for (const type of ['last-laps', 'best-laps', 'fuel', 'tires']) {
      const { svelte, mounted } = fakeSvelte();
      builtinBlocks(svelte).get(type)!.mount(target, blockOf(frame(), type));
      const [list] = mounted.map((each) => each.props);
      expect(list.area).toEqual({ width: 640, height: 360 });
      expect(list.unit).toBe(0.4);
    }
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

describe('the blocks of design', () => {
  it('gives each its props over the interface', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const types = ['text', 'image', 'time-of-day', 'signup-qr', 'ticker'];
    for (const type of types) modules.get(type)!.mount(target, blockOf(frame(), type));
    expect(mounted.map((each) => each.component)).toEqual([
      TextBlock,
      ImageBlock,
      TimeOfDayBlock,
      SignupQrBlock,
      TickerBlock,
    ]);
    expect(mounted.map((each) => Object.keys(each.props).sort())).toEqual([
      ['language', 'load', 'options', 'preview', 'replay', 'snapshot', 'source', 't'],
      ['image', 'options'],
      ['language', 'options'],
      ['load', 'options', 'preview', 'status', 't'],
      ['log', 'options', 't', 'unit'],
    ]);
  });

  it('hands the image and the logo the image the layout gives them, as the frame serves it', () => {
    const { svelte, mounted } = fakeSvelte();
    const modules = builtinBlocks(svelte);
    const shown = frame();
    modules.get('image')!.mount(target, blockOf(shown, 'image'));
    modules.get('logo')!.mount(target, blockOf(shown, 'logo'));
    const [image, logo] = mounted.map((each) => each.props);
    expect(image.image).toBeNull();
    expect(image.options).toEqual({ fit: 'contain' });
    shown.image = '/api/extensions/club/files/images/sponsor.png?v=1';
    expect(image.image).toBe(shown.image);
    expect(logo.image).toBe(shown.image);
  });

  it("hands the text and the time of day the display's language", () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    builtinBlocks(svelte)
      .get('text')!
      .mount(
        target,
        blockOf(shown, 'text', () => ({ text: 'Hi' })),
      );
    const [text] = mounted.map((each) => each.props);
    expect(text.language).toBe('en');
    expect(text.options).toMatchObject({ text: 'Hi', size: 'title', align: 'left', box: false });
    shown.language = 'de';
    expect(text.language).toBe('de');
  });

  it('hands the text the race and the name of the run as it is read', async () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const none = () => Promise.reject(new Error('none'));
    builtinBlocks(svelte, none, none, () => Promise.resolve('December night'))
      .get('text')!
      .mount(target, blockOf(shown, 'text'));
    const [text] = mounted.map((each) => each.props);
    expect(text.snapshot).toBe(shown.snapshot);
    expect(text.source).toBe('live');
    expect(text.preview).toBe(false);
    await expect((text.load as () => Promise<string | null>)()).resolves.toBe('December night');
  });

  it('hands the ticker the log as it is and the unit of its field', () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    builtinBlocks(svelte).get('ticker')!.mount(target, blockOf(shown, 'ticker'));
    const [ticker] = mounted.map((each) => each.props);
    expect(ticker.log).toBe(shown.log);
    expect(ticker.unit).toBe(0.4);
    expect(ticker.options).toEqual({ count: 5, move: true });
  });

  it('reads the sign-up for the block signup-qr as it is given, with the status and preview', async () => {
    const { svelte, mounted } = fakeSvelte();
    const shown = frame();
    const sight = { signup: { key: 'k3y', wifi_name: null }, origin: 'http://192.168.1.2:8080' };
    let reads = 0;
    const reader = () => {
      reads += 1;
      return Promise.resolve(sight);
    };
    const series = () => Promise.reject(new Error('none'));
    builtinBlocks(svelte, series, reader)
      .get('signup-qr')!
      .mount(target, blockOf(shown, 'signup-qr'));
    const [qr] = mounted.map((each) => each.props);
    await expect((qr.load as () => Promise<unknown>)()).resolves.toBe(sight);
    expect(reads).toBe(1);
    expect(qr.status).toBeNull();
    shown.status = { signups: { open: true, pending: 0, revision: 1 } } as Status;
    expect(qr.status).toBe(shown.status);
    expect(qr.preview).toBe(false);
    expect(qr.options).toEqual({ wifi: true });
  });
});

describe('the blocks of commands', () => {
  /** A race under way, with race control's buttons given and its login if
   * `role`, a block of `type` in a layout whose view has race control's
   * buttons at `controls`, and what it sent. */
  function commandsOf(
    type: string,
    controls: 'overlay' | 'phone' | 'chaos' | 'block',
    role: 'race_control' | null = 'race_control',
  ) {
    const sent: ClientMessage[] = [];
    const buttons = (() => {}) as unknown as RaceControl;
    const sources: ViewSources = {
      id: () => 'own-layout',
      snapshot: () =>
        ({
          state: 'running',
          start_lights: null,
          chaos_switches: [],
          track: { lanes: [] },
        }) as unknown as Snapshot,
      status: () => null,
      source: () => 'live',
      preview: () => false,
      connected: () => true,
      area: () => ({ width: 390, height: 844 }),
      lanes: () => [0],
      canChoose: () => true,
      chooseLanes: () => {},
      log: () => [],
      scheme: () => 'dark',
      language: () => 'en',
      revision: () => '',
      logo: () => null,
      trackLogo: () => null,
      showLogo: () => true,
      speed: () => 'scale',
      ghost: () => null,
      settings: () => [],
      options: () => ({}),
      t: (key: MessageKey) => translate('en', key),
      computed: () => '',
      commands: {
        role: () => role,
        raceControl: () => (role === null ? null : buttons),
        error: () => null,
        lost: () => false,
        send: (message) => sent.push(message),
      },
    };
    const block = new BlockContext(new ViewContext(sources), {
      area: () => ({ width: 390, height: 844 }),
      unit: () => 1,
      settings: () => [],
      options: () => ({}),
      commands: () => blockEntry(type)!.commands,
      controls: () => controls,
    });
    const { svelte, mounted } = fakeSvelte();
    builtinBlocks(svelte).get(type)!.mount(target, block);
    return { props: mounted[0].props, component: mounted[0].component, sent, buttons };
  }

  it('is the chaos view as a block: chaos for everyone, without a login', () => {
    const { component, props, sent } = commandsOf('chaos-button', 'overlay', null);
    expect(component).toBe(ChaosView);
    expect(Object.keys(props).sort()).toEqual([
      'block',
      'commands',
      'lost',
      'onchaos',
      'recovery',
      'replay',
      'snapshot',
      't',
    ]);
    expect(props.block).toBe(true);
    expect(props.commands).toBeUndefined();
    (props.onchaos as () => void)();
    expect(sent).toEqual([{ type: 'chaos' }]);
  });

  it("has race control's buttons in its place only where the layout has them there", () => {
    expect(commandsOf('chaos-button', 'chaos').props.commands).toBeDefined();
    expect(commandsOf('chaos-button', 'block').props.commands).toBeUndefined();
  });

  it("gives race control's bar its buttons, with the login and on a layout with that block", () => {
    const own = commandsOf('race-control', 'block');
    expect(own.component).toBe(RaceControlBlock);
    expect(Object.keys(own.props)).toEqual(['commands']);
    expect(own.props.commands).toBe(own.buttons);
    expect(commandsOf('race-control', 'block', null).props.commands).toBeNull();
    expect(commandsOf('race-control', 'overlay').props.commands).toBeNull();
  });

  it('is the phone view as a block, with its buttons and the lane choice of the interface', () => {
    const { component, props, sent } = commandsOf('phone', 'phone');
    expect(component).toBe(PhoneView);
    expect(Object.keys(props).sort()).toEqual([
      'block',
      'buttons',
      'error',
      'ghost',
      'lanes',
      'onchangelanes',
      'onchaos',
      'ontoggle',
      'replay',
      'showLogo',
      'snapshot',
      'speed',
      't',
      'toggleHeld',
      'trackLogo',
    ]);
    expect(props.block).toBe(true);
    expect(props.showLogo).toBe(true);
    expect(props.buttons).toEqual({ chaos: true, toggle: 'pause' });
    expect(props.onchangelanes).toBeTypeOf('function');
    (props.ontoggle as () => void)();
    (props.onchaos as () => void)();
    expect(sent).toEqual([{ type: 'pause' }, { type: 'chaos' }]);
    expect(commandsOf('phone', 'phone', null).props.buttons).toEqual({ chaos: true, toggle: null });
  });
});
