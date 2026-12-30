// The directory of the blocks, the small views a layout is made of: one
// entry per type of block, with its names, its group in the editor's
// palette, its icon, its own settings, its size in cells of the layout's
// grid and what it needs. Everything that asks about a block (drawing a
// layout, the editor, the check of a layout) asks here, by the block's
// type. The forms of the types are here too: a block built in has a plain
// name, a plugin's the id of its package and a name, apart by a dot, so
// the two never meet. See docs/development/views.md, "Blocks".

import type { LucideIcon } from '@lucide/svelte';
import Activity from '@lucide/svelte/icons/activity';
import AlarmClock from '@lucide/svelte/icons/alarm-clock';
import Award from '@lucide/svelte/icons/award';
import CalendarDays from '@lucide/svelte/icons/calendar-days';
import ChartLine from '@lucide/svelte/icons/chart-line';
import CircleDot from '@lucide/svelte/icons/circle-dot';
import CircleGauge from '@lucide/svelte/icons/circle-gauge';
import Clock from '@lucide/svelte/icons/clock';
import ClockArrowDown from '@lucide/svelte/icons/clock-arrow-down';
import Columns3 from '@lucide/svelte/icons/columns-3';
import Disc3 from '@lucide/svelte/icons/disc-3';
import Flag from '@lucide/svelte/icons/flag';
import Fuel from '@lucide/svelte/icons/fuel';
import Gauge from '@lucide/svelte/icons/gauge';
import Ghost from '@lucide/svelte/icons/ghost';
import GitFork from '@lucide/svelte/icons/git-fork';
import Image from '@lucide/svelte/icons/image';
import LayoutGrid from '@lucide/svelte/icons/layout-grid';
import ListOrdered from '@lucide/svelte/icons/list-ordered';
import Medal from '@lucide/svelte/icons/medal';
import Megaphone from '@lucide/svelte/icons/megaphone';
import Milestone from '@lucide/svelte/icons/milestone';
import CalendarClock from '@lucide/svelte/icons/calendar-clock';
import PanelBottom from '@lucide/svelte/icons/panel-bottom';
import PanelRight from '@lucide/svelte/icons/panel-right';
import PanelTop from '@lucide/svelte/icons/panel-top';
import PanelsTopLeft from '@lucide/svelte/icons/panels-top-left';
import QrCode from '@lucide/svelte/icons/qr-code';
import Repeat from '@lucide/svelte/icons/repeat';
import Rows3 from '@lucide/svelte/icons/rows-3';
import Siren from '@lucide/svelte/icons/siren';
import Smartphone from '@lucide/svelte/icons/smartphone';
import Sparkles from '@lucide/svelte/icons/sparkles';
import SquareKanban from '@lucide/svelte/icons/square-kanban';
import Split from '@lucide/svelte/icons/split';
import Timer from '@lucide/svelte/icons/timer';
import Type from '@lucide/svelte/icons/type';
import Watch from '@lucide/svelte/icons/watch';
import Zap from '@lucide/svelte/icons/zap';
import { isPartId } from '../appearance/validate';
import { bestLapsSettings } from '../blocks/bestLaps';
import { bestNoticeSettings } from '../blocks/bestNotice';
import { clockSettings } from '../blocks/clock';
import { eveningSettings } from '../blocks/evening';
import { footerSettings } from '../blocks/footer';
import { fuelSettings } from '../blocks/fuel';
import { headerSettings } from '../blocks/header';
import { heatPlanSettings } from '../blocks/heatPlan';
import { imageSettings } from '../blocks/image';
import { laneCardsSettings } from '../blocks/laneCards';
import { lapChartSettings } from '../blocks/lapChart';
import { lapsSettings } from '../blocks/laps';
import { lastLapsSettings } from '../blocks/lastLaps';
import { logoSettings } from '../blocks/logo';
import { sectorsSettings } from '../blocks/sectors';
import { seriesSettings } from '../blocks/series';
import { signupQrSettings } from '../blocks/signupQr';
import { standingsSettings } from '../blocks/standings';
import { startLightsSettings } from '../blocks/startLights';
import { textSettings } from '../blocks/text';
import { tickerSettings } from '../blocks/ticker';
import { timeOfDaySettings } from '../blocks/timeOfDay';
import { tiresSettings } from '../blocks/tires';
import type { FormDescription } from '../form/described';
import type { Label } from '../i18n';
import type { BlockType } from './blockApi';
import { entriesRevision } from './entriesRevision.svelte';
import type { PluginModuleSource } from './pluginModules';

export type { BlockType };

/** The groups of the editor's palette, in its order: the race, times,
 * the extras of kinds of race, design, commands and the blocks of
 * plugins. */
export const blockGroupIds = ['race', 'times', 'extras', 'design', 'commands', 'plugin'] as const;
export type BlockGroup = (typeof blockGroupIds)[number];

/** A size in cells of a layout's grid: columns, then rows. */
export type CellSize = readonly [columns: number, rows: number];

export interface BlockEntry {
  /** The type a layout names the block by. */
  type: BlockType;
  /** Built into SlotPilot, or of a plugin. */
  kind: 'builtin' | 'plugin';
  /** Its title in the palette and the editor, and the palette's note. */
  names: { title: Label; note: Label };
  group: BlockGroup;
  icon: LucideIcon;
  /** Its own settings, of the kinds a view may have too
   * (`viewSettingKinds`). */
  settings: FormDescription;
  /** The smallest field it fits in, and the one it gets when placed. */
  size: { min: CellSize; preferred: CellSize };
  /** Whether it shows lanes, and so follows the lanes the display shows. */
  lanes: boolean;
  /** The commands it gives: none, chaos (anyone may), or race control's
   * (with its login only; the phone's chaos too). */
  commands: BlockCommandKind;
  /** The id of the plugin's package, for a block of a plugin. */
  plugin?: string;
  /** Where the module of a plugin's block is served, and its plugin. */
  source?: PluginModuleSource;
}

/** The commands a block gives: none, chaos (anyone may), or race
 * control's (with its login only). */
export type BlockCommandKind = 'none' | 'chaos' | 'race_control';

/** The form of the type of a block built in. */
export const BUILTIN_BLOCK_TYPE = /^[a-z][a-z0-9-]{0,39}$/;

/** The form of the name of a plugin's block, after its plugin's id. */
export const PLUGIN_BLOCK_NAME = /^[a-z0-9][a-z0-9-]{0,39}$/;

/** Whether `type` is of the form of a block built in: a plain name of
 * `a-z 0-9 -`, starting with a letter, at most 40 characters. */
export function isBuiltinBlockType(type: string): boolean {
  return BUILTIN_BLOCK_TYPE.test(type);
}

/** The plugin and the name of a plugin's block type
 * (`<package>/<plugin>.<name>`), the plugin's id of the form of a part's
 * id (each part of which may start with a digit); `null` for a type of
 * another form. */
export function pluginBlockType(type: string): { plugin: string; name: string } | null {
  const dot = type.indexOf('.');
  if (dot < 0) return null;
  const plugin = type.slice(0, dot);
  const name = type.slice(dot + 1);
  return isPartId(plugin) && PLUGIN_BLOCK_NAME.test(name) ? { plugin, name } : null;
}

/** Whether `type` is of the form of a block's type, built in or of a
 * plugin; whether there is such a block is `blockEntry`'s question. */
export function isBlockType(type: unknown): type is BlockType {
  return typeof type === 'string' && (isBuiltinBlockType(type) || pluginBlockType(type) !== null);
}

/** What the blocks built in have in common so far: no settings unless
 * given, no commands. */
const builtin = { kind: 'builtin', settings: [], commands: 'none' } as const;

/** The blocks built in, in the palette's order. Their modules are in
 * views/builtinBlocks.ts. */
const builtinBlockEntries: readonly BlockEntry[] = [
  // The three parts of the TV big screen.
  {
    ...builtin,
    type: 'header',
    names: { title: { key: 'blocks.header.title' }, note: { key: 'blocks.header.note' } },
    group: 'race',
    icon: PanelTop,
    settings: headerSettings,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'lane-cards',
    names: {
      title: { key: 'blocks.lane_cards.title' },
      note: { key: 'blocks.lane_cards.note' },
    },
    group: 'race',
    icon: LayoutGrid,
    settings: laneCardsSettings,
    size: { min: [3, 3], preferred: [12, 10] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'footer',
    names: { title: { key: 'blocks.footer.title' }, note: { key: 'blocks.footer.note' } },
    group: 'race',
    icon: PanelBottom,
    settings: footerSettings,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  // The two parts of the timing tower.
  {
    ...builtin,
    type: 'tower-list',
    names: {
      title: { key: 'blocks.tower_list.title' },
      note: { key: 'blocks.tower_list.note' },
    },
    group: 'race',
    icon: Rows3,
    size: { min: [6, 4], preferred: [9, 12] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'tower-side',
    names: {
      title: { key: 'blocks.tower_side.title' },
      note: { key: 'blocks.tower_side.note' },
    },
    group: 'race',
    icon: PanelRight,
    size: { min: [2, 4], preferred: [3, 12] },
    lanes: false,
  },
  // The one part of the driver cockpit.
  {
    ...builtin,
    type: 'cockpit-cards',
    names: {
      title: { key: 'blocks.cockpit_cards.title' },
      note: { key: 'blocks.cockpit_cards.note' },
    },
    group: 'race',
    icon: Gauge,
    size: { min: [4, 4], preferred: [12, 12] },
    lanes: true,
  },
  // The two parts of the cockpit in columns.
  {
    ...builtin,
    type: 'cockpit-columns',
    names: {
      title: { key: 'blocks.cockpit_columns.title' },
      note: { key: 'blocks.cockpit_columns.note' },
    },
    group: 'race',
    icon: Columns3,
    size: { min: [4, 4], preferred: [12, 11] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'track-power',
    names: {
      title: { key: 'blocks.track_power.title' },
      note: { key: 'blocks.track_power.note' },
    },
    group: 'race',
    icon: Zap,
    size: { min: [3, 1], preferred: [12, 1] },
    lanes: false,
  },
  // The two parts of the sports gauges.
  {
    ...builtin,
    type: 'sport-header',
    names: {
      title: { key: 'blocks.sport_header.title' },
      note: { key: 'blocks.sport_header.note' },
    },
    group: 'race',
    icon: PanelTop,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'sport-dials',
    names: {
      title: { key: 'blocks.sport_dials.title' },
      note: { key: 'blocks.sport_dials.note' },
    },
    group: 'race',
    icon: CircleGauge,
    size: { min: [4, 4], preferred: [12, 11] },
    lanes: true,
  },
  // The two parts of the chronograph.
  {
    ...builtin,
    type: 'chrono-header',
    names: {
      title: { key: 'blocks.chrono_header.title' },
      note: { key: 'blocks.chrono_header.note' },
    },
    group: 'race',
    icon: PanelTop,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'chrono-watches',
    names: {
      title: { key: 'blocks.chrono_watches.title' },
      note: { key: 'blocks.chrono_watches.note' },
    },
    group: 'race',
    icon: Watch,
    size: { min: [4, 4], preferred: [12, 11] },
    lanes: true,
  },
  // The two parts of the vintage board.
  {
    ...builtin,
    type: 'vintage-board',
    names: {
      title: { key: 'blocks.vintage_board.title' },
      note: { key: 'blocks.vintage_board.note' },
    },
    group: 'race',
    icon: PanelsTopLeft,
    size: { min: [6, 4], preferred: [9, 12] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'vintage-clock',
    names: {
      title: { key: 'blocks.vintage_clock.title' },
      note: { key: 'blocks.vintage_clock.note' },
    },
    group: 'race',
    icon: AlarmClock,
    size: { min: [2, 4], preferred: [3, 12] },
    lanes: false,
  },
  // The three parts of the lane boards.
  {
    ...builtin,
    type: 'boards-header',
    names: {
      title: { key: 'blocks.boards_header.title' },
      note: { key: 'blocks.boards_header.note' },
    },
    group: 'race',
    icon: PanelTop,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'lane-boards',
    names: {
      title: { key: 'blocks.lane_boards.title' },
      note: { key: 'blocks.lane_boards.note' },
    },
    group: 'race',
    icon: SquareKanban,
    size: { min: [4, 4], preferred: [12, 10] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'boards-footer',
    names: {
      title: { key: 'blocks.boards_footer.title' },
      note: { key: 'blocks.boards_footer.note' },
    },
    group: 'race',
    icon: PanelBottom,
    size: { min: [6, 1], preferred: [12, 1] },
    lanes: false,
  },
  // The blocks of the race.
  {
    ...builtin,
    type: 'clock',
    names: { title: { key: 'blocks.clock.title' }, note: { key: 'blocks.clock.note' } },
    group: 'race',
    icon: Timer,
    settings: clockSettings,
    size: { min: [2, 1], preferred: [4, 2] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'laps',
    names: { title: { key: 'blocks.laps.title' }, note: { key: 'blocks.laps.note' } },
    group: 'race',
    icon: Repeat,
    settings: lapsSettings,
    size: { min: [2, 1], preferred: [3, 2] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'standings',
    names: { title: { key: 'blocks.standings.title' }, note: { key: 'blocks.standings.note' } },
    group: 'race',
    icon: ListOrdered,
    settings: standingsSettings,
    size: { min: [3, 2], preferred: [4, 8] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'start-lights',
    names: {
      title: { key: 'blocks.start_lights.title' },
      note: { key: 'blocks.start_lights.note' },
    },
    group: 'race',
    icon: CircleDot,
    settings: startLightsSettings,
    size: { min: [2, 2], preferred: [4, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'status',
    names: { title: { key: 'blocks.status.title' }, note: { key: 'blocks.status.note' } },
    group: 'race',
    icon: Activity,
    size: { min: [2, 1], preferred: [3, 1] },
    lanes: false,
  },
  // The blocks of times and analysis.
  {
    ...builtin,
    type: 'last-laps',
    names: { title: { key: 'blocks.last_laps.title' }, note: { key: 'blocks.last_laps.note' } },
    group: 'times',
    icon: ClockArrowDown,
    settings: lastLapsSettings,
    size: { min: [3, 2], preferred: [6, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'best-laps',
    names: { title: { key: 'blocks.best_laps.title' }, note: { key: 'blocks.best_laps.note' } },
    group: 'times',
    icon: Medal,
    settings: bestLapsSettings,
    size: { min: [3, 2], preferred: [4, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'lap-chart',
    names: { title: { key: 'blocks.lap_chart.title' }, note: { key: 'blocks.lap_chart.note' } },
    group: 'times',
    icon: ChartLine,
    settings: lapChartSettings,
    size: { min: [3, 2], preferred: [6, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'sectors',
    names: { title: { key: 'blocks.sectors.title' }, note: { key: 'blocks.sectors.note' } },
    group: 'times',
    icon: Split,
    settings: sectorsSettings,
    size: { min: [3, 2], preferred: [6, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'ghost',
    names: { title: { key: 'blocks.ghost.title' }, note: { key: 'blocks.ghost.note' } },
    group: 'times',
    icon: Ghost,
    size: { min: [3, 1], preferred: [6, 3] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'best-notice',
    names: {
      title: { key: 'blocks.best_notice.title' },
      note: { key: 'blocks.best_notice.note' },
    },
    group: 'times',
    icon: Sparkles,
    settings: bestNoticeSettings,
    size: { min: [2, 1], preferred: [4, 2] },
    lanes: false,
  },
  // The extras of the kinds of race.
  {
    ...builtin,
    type: 'fuel',
    names: { title: { key: 'blocks.fuel.title' }, note: { key: 'blocks.fuel.note' } },
    group: 'extras',
    icon: Fuel,
    settings: fuelSettings,
    size: { min: [3, 2], preferred: [5, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'tires',
    names: { title: { key: 'blocks.tires.title' }, note: { key: 'blocks.tires.note' } },
    group: 'extras',
    icon: Disc3,
    settings: tiresSettings,
    size: { min: [3, 2], preferred: [4, 4] },
    lanes: true,
  },
  {
    ...builtin,
    type: 'heat-plan',
    names: { title: { key: 'blocks.heat_plan.title' }, note: { key: 'blocks.heat_plan.note' } },
    group: 'extras',
    icon: CalendarDays,
    settings: heatPlanSettings,
    size: { min: [4, 2], preferred: [8, 4] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'bracket',
    names: { title: { key: 'blocks.bracket.title' }, note: { key: 'blocks.bracket.note' } },
    group: 'extras',
    icon: GitFork,
    size: { min: [4, 3], preferred: [12, 8] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'evening',
    names: { title: { key: 'blocks.evening.title' }, note: { key: 'blocks.evening.note' } },
    group: 'extras',
    icon: CalendarClock,
    settings: eveningSettings,
    size: { min: [3, 2], preferred: [4, 5] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'series',
    names: { title: { key: 'blocks.series.title' }, note: { key: 'blocks.series.note' } },
    group: 'extras',
    icon: Milestone,
    settings: seriesSettings,
    size: { min: [3, 2], preferred: [4, 6] },
    lanes: false,
  },
  // The blocks of design: the logo, the club's own words and images, the
  // time of day, the sign-up's codes and a band of race events.
  {
    ...builtin,
    type: 'logo',
    names: { title: { key: 'blocks.logo.title' }, note: { key: 'blocks.logo.note' } },
    group: 'design',
    icon: Award,
    settings: logoSettings,
    size: { min: [2, 1], preferred: [3, 2] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'text',
    names: { title: { key: 'blocks.text.title' }, note: { key: 'blocks.text.note' } },
    group: 'design',
    icon: Type,
    settings: textSettings,
    size: { min: [2, 1], preferred: [6, 1] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'image',
    names: { title: { key: 'blocks.image.title' }, note: { key: 'blocks.image.note' } },
    group: 'design',
    icon: Image,
    settings: imageSettings,
    size: { min: [1, 1], preferred: [3, 2] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'time-of-day',
    names: {
      title: { key: 'blocks.time_of_day.title' },
      note: { key: 'blocks.time_of_day.note' },
    },
    group: 'design',
    icon: Clock,
    settings: timeOfDaySettings,
    size: { min: [2, 1], preferred: [3, 2] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'signup-qr',
    names: {
      title: { key: 'blocks.signup_qr.title' },
      note: { key: 'blocks.signup_qr.note' },
    },
    group: 'design',
    icon: QrCode,
    settings: signupQrSettings,
    size: { min: [2, 2], preferred: [4, 4] },
    lanes: false,
  },
  {
    ...builtin,
    type: 'ticker',
    names: { title: { key: 'blocks.ticker.title' }, note: { key: 'blocks.ticker.note' } },
    group: 'design',
    icon: Megaphone,
    settings: tickerSettings,
    size: { min: [4, 1], preferred: [12, 1] },
    lanes: false,
  },
  // The blocks of commands: the chaos button and the phone are the views
  // of the same names as blocks, race control's buttons a bar of their
  // own. What they give needs the login it needs on every view.
  {
    ...builtin,
    type: 'chaos-button',
    names: {
      title: { key: 'blocks.chaos_button.title' },
      note: { key: 'blocks.chaos_button.note' },
    },
    group: 'commands',
    icon: Siren,
    size: { min: [2, 2], preferred: [4, 4] },
    lanes: false,
    commands: 'chaos',
  },
  {
    ...builtin,
    type: 'race-control',
    names: {
      title: { key: 'blocks.race_control.title' },
      note: { key: 'blocks.race_control.note' },
    },
    group: 'commands',
    icon: Flag,
    size: { min: [4, 1], preferred: [12, 2] },
    lanes: false,
    commands: 'race_control',
  },
  {
    ...builtin,
    type: 'phone',
    names: { title: { key: 'blocks.phone.title' }, note: { key: 'blocks.phone.note' } },
    group: 'commands',
    icon: Smartphone,
    size: { min: [3, 4], preferred: [4, 12] },
    lanes: true,
    commands: 'race_control',
  },
];

/** The lists the lookups read: the blocks built in, then those of the
 * plugins that are on. */
let lists = listsOf([]);

function listsOf(plugins: readonly BlockEntry[]) {
  const entries = plugins.length === 0 ? builtinBlockEntries : [...builtinBlockEntries, ...plugins];
  return { entries, byType: new Map(entries.map((entry) => [entry.type, entry])) };
}

/** Puts the blocks of plugins into the directory, in place of those put
 * there before, after the blocks built in; one whose type is not of a
 * plugin's form, or came before, is left out. The directory of the views
 * makes them (`registerPackageEntries` in directory.ts, which counts up the
 * revision of the entries), so this file needs none of it. */
export function putPluginBlockEntries(entries: readonly BlockEntry[]): void {
  const seen = new Set(builtinBlockEntries.map((entry) => entry.type));
  lists = listsOf(
    entries.filter((entry) => {
      if (pluginBlockType(entry.type) === null || seen.has(entry.type)) return false;
      seen.add(entry.type);
      return true;
    }),
  );
}

/** Every block there is: those built in, then those of plugins. Read as
 * state, like the lookups of the views. */
export function blockEntries(): readonly BlockEntry[] {
  void entriesRevision.current;
  return lists.entries;
}

/** The block of `type`; `null` for one there is none of, which a layout
 * shows as an empty field. */
export function blockEntry(type: BlockType): BlockEntry | null {
  void entriesRevision.current;
  return lists.byType.get(type) ?? null;
}
