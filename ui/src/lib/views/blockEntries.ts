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
import Award from '@lucide/svelte/icons/award';
import CircleDot from '@lucide/svelte/icons/circle-dot';
import LayoutGrid from '@lucide/svelte/icons/layout-grid';
import ListOrdered from '@lucide/svelte/icons/list-ordered';
import PanelBottom from '@lucide/svelte/icons/panel-bottom';
import PanelTop from '@lucide/svelte/icons/panel-top';
import Repeat from '@lucide/svelte/icons/repeat';
import Timer from '@lucide/svelte/icons/timer';
import { isValidId } from '../appearance/validate';
import { clockSettings } from '../blocks/clock';
import { laneCardsSettings } from '../blocks/laneCards';
import { lapsSettings } from '../blocks/laps';
import { logoSettings } from '../blocks/logo';
import { standingsSettings } from '../blocks/standings';
import { startLightsSettings } from '../blocks/startLights';
import type { FormDescription } from '../form/described';
import type { Label } from '../i18n';
import type { BlockType } from './blockApi';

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
   * (with its login only). */
  commands: 'none' | 'chaos' | 'race_control';
  /** The id of the plugin's package, for a block of a plugin. */
  plugin?: string;
}

/** The form of the type of a block built in. */
export const BUILTIN_BLOCK_TYPE = /^[a-z][a-z0-9-]{0,39}$/;

/** The form of the name of a plugin's block, after its package's id. */
export const PLUGIN_BLOCK_NAME = /^[a-z0-9][a-z0-9-]{0,39}$/;

/** Whether `type` is of the form of a block built in: a plain name of
 * `a-z 0-9 -`, starting with a letter, at most 40 characters. */
export function isBuiltinBlockType(type: string): boolean {
  return BUILTIN_BLOCK_TYPE.test(type);
}

/** The package and the name of a plugin's block type
 * (`<package-id>.<name>`), the id of the form of a package's id (which may
 * start with a digit); `null` for a type of another form. */
export function pluginBlockType(type: string): { plugin: string; name: string } | null {
  const dot = type.indexOf('.');
  if (dot < 0) return null;
  const plugin = type.slice(0, dot);
  const name = type.slice(dot + 1);
  return isValidId(plugin) && PLUGIN_BLOCK_NAME.test(name) ? { plugin, name } : null;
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
  // The logo, for the starter layout here; the other blocks of design
  // follow.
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
];

/** Every block there is. */
export function blockEntries(): readonly BlockEntry[] {
  return builtinBlockEntries;
}

/** The block of `type`; `null` for one there is none of, which a layout
 * shows as an empty field. */
export function blockEntry(type: BlockType): BlockEntry | null {
  return blockEntries().find((entry) => entry.type === type) ?? null;
}
